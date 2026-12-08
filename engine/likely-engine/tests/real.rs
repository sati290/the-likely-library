//! The dev edition's 135M Q8_0 GGUF (`testdata/weights.rs`): golden logit and coder fingerprints,
//! and round trips through find and decode (docs/spec/validation.md#tests). Natively and under
//! wasmtime, scalar and SIMD128, these are the drift check in CI: ignored by default, as they need
//! the download (engine/README.md).

#[cfg(not(target_family = "wasm"))]
use likely_engine::Parallel;
use likely_engine::coder::Address;
use likely_engine::{End, Fnv, Model, Serial, fingerprint, open};

#[path = "../../testdata/weights.rs"]
mod weights;

/// The logit fingerprint over 256 greedy steps from token 0, and the last token: changes only with
/// the engine's numerics (then it's a new edition, docs/spec/editions.md#what-an-edition-is) or the
/// weights.
const LOGITS_256: (u32, u32) = (0x0ba8_bea3, 260);

/// The coder fingerprints of two fixed addresses, with their token counts: change as
/// [`LOGITS_256`] does, or with the coder. The first is a text's (`likely encode`) and ends at
/// end-of-text; random addresses run to the cap of 256, as the second does.
const CODER_256: [(&str, usize, u32); 2] = [
    ("1fgprejcsiirv", 8, 0xb891_4866),
    ("vutsrqponmlkjihgfedcba9876543210", 256, 0x1131_04ad),
];

const TEXT: &str = "The library holds every text there is, and each one has an address of its own.";

fn model() -> Box<dyn Model<'static>> {
    open(weights::gguf()).unwrap()
}

/// Four threads, each a contiguous share of the jobs (natively: WASM is one thread,
/// docs/decisions/0020-wasm-single-thread.md; the order of the jobs is checked in `tiny.rs`).
#[cfg(not(target_family = "wasm"))]
struct Threads;

#[cfg(not(target_family = "wasm"))]
impl Parallel for Threads {
    fn threads(&self) -> usize {
        4
    }
    fn for_each(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
        std::thread::scope(|s| {
            for t in 0..4 {
                s.spawn(move || (n * t / 4..n * (t + 1) / 4).for_each(f));
            }
        });
    }
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn logit_fingerprint() {
    let m = model();
    let mut st = m.state(256);
    let (fp, last) = fingerprint(&mut *st, 256, &Serial);
    assert_eq!((fp.0, last), LOGITS_256, "{fp}, last {last}");
    #[cfg(not(target_family = "wasm"))]
    {
        let (fp, last) = fingerprint(&mut *st, 256, &Threads);
        assert_eq!((fp.0, last), LOGITS_256, "4 threads");
    }
}

/// Decodes `address`: its bytes, end, shortest address and coder fingerprint.
fn decode(m: &dyn Model, cap: usize, address: &str) -> (Vec<u8>, usize, End, Address, Fnv) {
    let mut dec = m.decoder(cap).unwrap();
    dec.start(Address::parse(address).unwrap());
    let mut bytes = vec![];
    while let Some(t) = dec.next(&Serial) {
        bytes.extend(dec.bytes(t.id));
    }
    let end = dec.end().unwrap();
    (
        bytes,
        dec.tokens(),
        end,
        dec.shortest().unwrap(),
        dec.fingerprint(),
    )
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn coder_fingerprints() {
    let m = model();
    for ((address, tokens, fp), end) in CODER_256.into_iter().zip([End::Eot, End::Cap]) {
        let (_, n, e, _, f) = decode(&*m, 256, address);
        assert_eq!(
            (n, e, f.0),
            (tokens, end, fp),
            "{address}: {n} tokens, {e:?}, {f}"
        );
    }
}

/// Find, then decode the address found: the same text, ending at end-of-text unless at the cap,
/// and find's address is the document's shortest.
fn round_trip(m: &dyn Model, cap: usize, text: &str) -> usize {
    let mut enc = m.encoder(cap).unwrap();
    enc.start(text).unwrap();
    let found = loop {
        if let Some(f) = enc.step(&Serial, 64) {
            break f;
        }
    };
    assert!(!found.dropped, "{text:?}");
    let (bytes, n, end, shortest, _) = decode(m, cap, &found.address.to_string());
    assert_eq!(bytes, text.as_bytes(), "{text:?}");
    assert_eq!(n, found.tokens, "{text:?}");
    assert_eq!(end, if n == cap { End::Cap } else { End::Eot }, "{text:?}");
    assert_eq!(shortest, found.address, "{text:?}");
    found.tokens
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn round_trips() {
    let m = model();
    assert_eq!(round_trip(&*m, 256, ""), 0);
    round_trip(&*m, 256, TEXT);
    round_trip(
        &*m,
        256,
        "Ünïcödé: 日本語のテキスト, Ελληνικά, Кириллица, emoji 🦀🌍 and math ∑∫√.",
    );
    round_trip(
        &*m,
        256,
        "qzx vbnm,,, 0x3f!! ~~kjhg 9 9 9 ## zzZZzz\tµ§ ¿qué? )))((( xkcd",
    );
    // Exactly at the cap: no end-of-text.
    let n = round_trip(&*m, 256, TEXT);
    assert_eq!(round_trip(&*m, n, TEXT), n);
}
