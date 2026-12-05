//! The library's API (`Library`, `Decoder`, `Encoder`) on the tiny test model, with no download:
//! the document rules, round trips, and that decoders and encoders never affect one another
//! (ENGINE.md, *Validation*).

use likely_engine::coder::Address;
use likely_engine::gguf::Gguf;
use likely_engine::{
    Decoder, EOT, End, Engine, Fnv, Found, Library, Model, ModelState, Serial, TooLong,
    tokenizer::Tokenizer,
};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");
const TEXT: &str = "The library holds every text there is, and each one has an address of its own.";

/// The coder fingerprints of two fixed addresses (one ends at end-of-text, one at a cap of 256): change only with the engine's numerics, the
/// coder or the tiny model (ENGINE.md, *Validation*).
const GOLDEN: [(&str, usize, u32); 2] = [
    ("abc", 185, 0x207d_84c7),
    ("vutsrqponmlkjihgfedcba9876543210", 256, 0xc7e0_1dbc),
];

fn library(cap: usize) -> Library<Model<'static>> {
    Library::open(&Gguf::parse(GGUF).unwrap(), cap).unwrap()
}

/// A whole decoded document.
#[derive(Debug, PartialEq)]
struct Doc {
    ids: Vec<u32>,
    bytes: Vec<u8>,
    end: End,
    shortest: Address,
    fingerprint: Fnv,
}

fn decode(lib: &Library<Model>, dec: &mut Decoder<ModelState>, address: &str) -> Doc {
    dec.open(Address::parse(address).unwrap());
    let (mut ids, mut bytes) = (vec![], vec![]);
    while let Some(t) = dec.next(lib, &Serial) {
        assert!(t.freq >= 1 && (t.freq as u64) < t.total);
        ids.push(t.id);
        bytes.extend(t.bytes);
    }
    assert_eq!(dec.next(lib, &Serial), None, "after the end");
    let end = dec.end().unwrap();
    // End-of-text is returned, and not counted.
    assert_eq!(ids.last() == Some(&EOT), end == End::Eot);
    assert_eq!(dec.tokens(), ids.len() - (end == End::Eot) as usize);
    Doc {
        ids,
        bytes,
        end,
        shortest: dec.shortest().unwrap(),
        fingerprint: dec.fingerprint(),
    }
}

fn find(lib: &Library<Model>, text: &str, chunk: usize) -> Found {
    let mut enc = lib.encoder();
    let steps = enc.start(lib, text).unwrap();
    for i in 1.. {
        if let Some(f) = enc.step(lib, &Serial, chunk) {
            assert_eq!(enc.progress(), (0, 0), "idle after");
            return f;
        }
        assert_eq!(enc.progress(), (i * chunk, steps));
    }
    unreachable!()
}

/// Addresses from an LCG's high bits, as base32.
fn addresses(n: usize, chars: usize) -> Vec<String> {
    let mut x = 7u32;
    (0..n)
        .map(|_| {
            (0..chars)
                .map(|_| {
                    x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    char::from_digit((x >> 16) % 32, 32).unwrap()
                })
                .collect()
        })
        .collect()
}

#[test]
fn golden_fingerprints() {
    let lib = library(256);
    let mut dec = lib.decoder();
    for (address, tokens, fp) in GOLDEN {
        let d = decode(&lib, &mut dec, address);
        assert_eq!(
            (dec.tokens(), d.fingerprint.0),
            (tokens, fp),
            "{address}: {} tokens, {}",
            dec.tokens(),
            d.fingerprint
        );
    }
}

#[test]
fn shortest_address_decodes_the_same() {
    let lib = library(256);
    let mut dec = lib.decoder();
    for a in addresses(8, 40) {
        let d = decode(&lib, &mut dec, &a);
        assert_eq!(decode(&lib, &mut dec, &d.shortest.to_string()), d, "{a}");
        // Appended zeros change nothing.
        assert_eq!(decode(&lib, &mut dec, &format!("{a}000")), d, "{a}000");
    }
}

#[test]
fn find_then_open() {
    let lib = library(256);
    let found = find(&lib, TEXT, usize::MAX);
    let mut ids = vec![];
    lib.tokenizer().encode(TEXT, &mut ids);
    assert_eq!(found.tokens, ids.len());
    assert!(!found.dropped);
    let d = decode(&lib, &mut lib.decoder(), &found.address.to_string());
    assert_eq!(d.bytes, TEXT.as_bytes());
    assert_eq!(d.ids[..ids.len()], ids);
    assert_eq!(d.end, End::Eot);
    // Find encodes what decoding walks: its address is the document's shortest.
    assert_eq!(d.shortest, found.address);
}

#[test]
fn find_in_any_chunks() {
    let lib = library(256);
    let want = find(&lib, TEXT, usize::MAX);
    for chunk in [1, 2, 3, 7, 64] {
        assert_eq!(find(&lib, TEXT, chunk), want, "chunks of {chunk}");
    }
}

#[test]
fn empty() {
    let lib = library(256);
    let found = find(&lib, "", 1);
    assert_eq!(
        (found.address.to_string(), found.tokens),
        (String::new(), 0)
    );
    let d = decode(&lib, &mut lib.decoder(), "");
    assert_eq!((d.ids, d.end), (vec![EOT], End::Eot));
    assert_eq!(d.shortest.to_string(), "");
}

#[test]
fn cap() {
    let mut ids = vec![];
    let t = Tokenizer::from_gguf(&Gguf::parse(GGUF).unwrap()).unwrap();
    t.encode(TEXT, &mut ids);
    let n = ids.len();
    // Exactly at the cap: no end-of-text, and the document stops there.
    let lib = library(n);
    let found = find(&lib, TEXT, 5);
    let d = decode(&lib, &mut lib.decoder(), &found.address.to_string());
    assert_eq!(
        (d.ids, d.bytes, d.end),
        (ids, TEXT.as_bytes().to_vec(), End::Cap)
    );
    assert_eq!(d.shortest, found.address);
    // One token over.
    let lib = library(n - 1);
    assert_eq!(
        lib.encoder().start(&lib, TEXT),
        Err(TooLong {
            tokens: n,
            cap: n - 1
        })
    );
    // Random documents stop at the cap.
    let lib = library(4);
    let mut dec = lib.decoder();
    for a in addresses(4, 40) {
        let d = decode(&lib, &mut dec, &a);
        assert!(d.ids.len() <= 4 && (d.end == End::Cap) == (d.ids.len() == 4 && d.ids[3] != EOT));
    }
}

#[test]
fn bad_cap() {
    let g = Gguf::parse(GGUF).unwrap();
    assert!(Library::open(&g, 0).is_err());
    assert!(Library::open(&g, 8192).is_ok());
    assert!(Library::open(&g, 8193).is_err());
}

#[test]
fn idle() {
    let lib = library(16);
    let mut dec = lib.decoder();
    assert_eq!(dec.next(&lib, &Serial), None);
    assert_eq!(
        (dec.end(), dec.shortest(), dec.fingerprint()),
        (None, None, Fnv::default())
    );
    let mut enc = lib.encoder();
    assert_eq!(enc.step(&lib, &Serial, 1), None);
    assert_eq!(enc.progress(), (0, 0));
}

/// Decoders and encoders stepped in turn give what each gives alone.
#[test]
fn interleaved() {
    let lib = library(256);
    let addrs = addresses(2, 40);
    let alone: Vec<Doc> = addrs
        .iter()
        .map(|a| decode(&lib, &mut lib.decoder(), a))
        .collect();
    let found = find(&lib, TEXT, usize::MAX);

    let mut decs = [lib.decoder(), lib.decoder()];
    let mut got = [vec![], vec![]];
    for (d, a) in decs.iter_mut().zip(&addrs) {
        d.open(Address::parse(a).unwrap());
    }
    let mut enc = lib.encoder();
    enc.start(&lib, TEXT).unwrap();
    let mut found2 = None;
    loop {
        let mut busy = false;
        for (d, g) in decs.iter_mut().zip(&mut got) {
            if let Some(t) = d.next(&lib, &Serial) {
                g.push(t.id);
                busy = true;
            }
        }
        if found2.is_none() {
            found2 = enc.step(&lib, &Serial, 1);
            busy = true;
        }
        if !busy {
            break;
        }
    }
    for i in 0..2 {
        assert_eq!(got[i], alone[i].ids);
        assert_eq!(decs[i].fingerprint(), alone[i].fingerprint);
        assert_eq!(decs[i].shortest().unwrap(), alone[i].shortest);
    }
    assert_eq!(found2.unwrap(), found);
}

/// A decoder and an encoder on two threads, sharing one library.
#[cfg(not(target_family = "wasm"))]
#[test]
fn threads() {
    let lib = library(256);
    let a = &addresses(1, 40)[0];
    let alone = decode(&lib, &mut lib.decoder(), a);
    let found = find(&lib, TEXT, usize::MAX);
    std::thread::scope(|s| {
        let d = s.spawn(|| decode(&lib, &mut lib.decoder(), a));
        let f = s.spawn(|| find(&lib, TEXT, 3));
        assert_eq!(d.join().unwrap(), alone);
        assert_eq!(f.join().unwrap(), found);
    });
}

/// The Q8_0 engine as a library's forward pass directly, without [`Model`].
#[test]
fn generic_engine() {
    let g = Gguf::parse(GGUF).unwrap();
    let lib = Library::new(
        Engine::new(&g).unwrap(),
        Tokenizer::from_gguf(&g).unwrap(),
        256,
    )
    .unwrap();
    let mut dec = lib.decoder();
    dec.open(Address::parse(GOLDEN[0].0).unwrap());
    while dec.next(&lib, &Serial).is_some() {}
    assert_eq!(dec.fingerprint().0, GOLDEN[0].2);
}
