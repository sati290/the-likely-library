//! The coder against `coder-vectors.json`, made by `tools/coder-vectors.js` from `poc/coder.js`
//! (docs/architecture.md#validation), plus round trips. No model: the frequency tables come from the
//! script's synthetic model, rebuilt here bit for bit.

use likely_engine::coder::{Address, FREQ_TOTAL, Freqs, IntervalDecoder, IntervalEncoder};
use likely_engine::{Error, Fnv};
use serde_json::Value;

const VECTORS: &str = include_str!("coder-vectors.json");

fn vectors(section: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(VECTORS).unwrap();
    all[section].as_array().unwrap().clone()
}

fn num(c: &Value, key: &str) -> u64 {
    c[key].as_u64().unwrap_or_else(|| panic!("{key} in {c}"))
}

fn float(c: &Value, key: &str) -> f64 {
    c[key].as_f64().unwrap()
}

fn text<'a>(c: &'a Value, key: &str) -> &'a str {
    c[key].as_str().unwrap()
}

fn list(c: &Value, key: &str) -> Vec<u32> {
    c[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as u32)
        .collect()
}

/// The synthetic model of `tools/coder-vectors.js`.
struct Toy {
    v: usize,
    spread: f64,
    bias0: f64,
    state: u32,
    logits: Vec<f32>,
}

fn xs32(mut s: u32) -> u32 {
    s ^= s << 13;
    s ^= s >> 17;
    s ^ (s << 5)
}

impl Toy {
    fn new(c: &Value) -> Toy {
        let v = num(c, "v") as usize;
        let (spread, bias0) = (float(c, "spread"), float(c, "bias0"));
        Toy {
            v,
            spread,
            bias0,
            state: num(c, "seed") as u32,
            logits: vec![0.0; v],
        }
    }

    fn fill(&mut self) -> &[f32] {
        let mut s = self.state;
        for (i, l) in self.logits.iter_mut().enumerate() {
            s = xs32(s);
            let bias = if i == 0 { self.bias0 } else { 0.0 };
            *l = ((s >> 8) as f64 / 16_777_216.0 * self.spread - self.spread / 2.0 + bias) as f32;
        }
        &self.logits
    }

    /// Steps `tok` and returns the logits after it.
    fn step(&mut self, tok: u32) -> &[f32] {
        self.state = (self.state ^ (tok + 1)).wrapping_mul(0x9e37_79b1).max(1);
        self.fill()
    }
}

/// Decodes as `poc/library.js` does: from token 0 to end-of-text or the cap. The tokens, whether
/// it reached end-of-text, the shortest address and the fingerprint.
fn decode(c: &Value, address: Address) -> (Vec<u32>, bool, Address, Fnv) {
    let mut model = Toy::new(c);
    let mut freqs = Freqs::new(model.v);
    let mut dec = IntervalDecoder::new(address);
    let mut syms = Vec::new();
    let mut prev = 0;
    let mut eos = false;
    while syms.len() < num(c, "cap") as usize {
        freqs.quantize(model.step(prev));
        prev = dec.step(&freqs);
        if prev == 0 {
            eos = true;
            break;
        }
        syms.push(prev);
    }
    (syms, eos, dec.shortest(), dec.fingerprint())
}

/// Encodes `syms`, followed by end-of-text unless they reach the cap.
fn encode(c: &Value, syms: &[u32]) -> Address {
    let mut model = Toy::new(c);
    let mut freqs = Freqs::new(model.v);
    let mut enc = IntervalEncoder::default();
    let eos = (syms.len() < num(c, "cap") as usize).then_some(0);
    let mut prev = 0;
    for &s in syms.iter().chain(&eos) {
        freqs.quantize(model.step(prev));
        enc.step(&freqs, s);
        prev = s;
    }
    enc.address()
}

#[test]
fn quantize_matches_the_vectors() {
    for c in vectors("quantize") {
        let mut model = Toy::new(&c);
        let mut freqs = Freqs::new(model.v);
        freqs.quantize(model.fill());
        assert_eq!(freqs.total(), num(&c, "total"), "{c}");
        assert!(freqs.total() <= FREQ_TOTAL as u64);
        let mut fp = Fnv::default();
        freqs.hash_into(&mut fp);
        assert_eq!(fp.to_string(), text(&c, "fp"), "{c}");
        for (i, f) in list(&c, "at").into_iter().zip(list(&c, "freq")) {
            assert_eq!(freqs.freqs()[i as usize], f, "{c}");
        }
        assert!(freqs.freqs().iter().all(|&f| f >= 1));
    }
}

#[test]
fn decode_matches_the_vectors() {
    for c in vectors("decode") {
        let (syms, eos, shortest, fp) = decode(&c, Address::parse(text(&c, "address")).unwrap());
        assert_eq!(syms, list(&c, "symbols"), "{c}");
        assert_eq!(eos, text(&c, "end") == "eos", "{c}");
        assert_eq!(shortest.to_string(), text(&c, "shortest"), "{c}");
        assert_eq!(fp.to_string(), text(&c, "fp"), "{c}");
    }
}

#[test]
fn encode_matches_the_vectors() {
    for c in vectors("encode") {
        let address = encode(&c, &list(&c, "symbols"));
        assert_eq!(address.to_string(), text(&c, "address"), "{c}");
    }
}

#[test]
fn addresses_match_the_vectors() {
    for c in vectors("address") {
        let a = Address::parse(text(&c, "input")).unwrap();
        assert_eq!(a.bits(), num(&c, "n"), "{c}");
        assert_eq!(a.to_string(), text(&c, "canonical"), "{c}");
        let canonical = Address::parse(text(&c, "canonical")).unwrap();
        assert_eq!(canonical.to_string(), text(&c, "canonical"), "{c}");
    }
    assert_eq!(Address::parse("0w"), Err(Error::Address('w')));
    assert_eq!(Address::parse("é"), Err(Error::Address('é')));
    assert_eq!(Address::from_bytes(&[0x84, 0x20]).to_string(), "ggg");
    assert_eq!(Address::from_bytes(&[]).to_string(), "");
}

/// A document's shortest address, and its encoding, decode to the same document; appending
/// zeros to an address changes nothing.
#[test]
fn round_trips() {
    for c in vectors("decode") {
        let shortest = Address::parse(text(&c, "shortest")).unwrap();
        let (syms, eos, again, fp) = decode(&c, shortest.clone());
        assert_eq!(syms, list(&c, "symbols"), "{c}");
        assert_eq!(eos, text(&c, "end") == "eos", "{c}");
        assert_eq!(again.to_string(), text(&c, "shortest"), "{c}");
        assert_eq!(fp.to_string(), text(&c, "fp"), "{c}");
        let padded = Address::parse(&format!("{shortest}000")).unwrap();
        assert_eq!(decode(&c, padded).0, syms, "{c}");
        // Encoding reaches the same interval, so the same shortest address.
        assert_eq!(encode(&c, &syms).to_string(), text(&c, "shortest"), "{c}");
    }
}

/// Every point decodes, the remainder included: the top of the interval goes to the last token.
#[test]
fn top_of_the_interval_is_the_last_token() {
    let mut freqs = Freqs::new(3);
    freqs.quantize(&[0.0, 0.0, 0.0]);
    let mut dec = IntervalDecoder::new(Address::parse(&"v".repeat(40)).unwrap());
    for _ in 0..20 {
        assert_eq!(dec.step(&freqs), 2);
    }
}
