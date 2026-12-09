//! The API on the dev edition's 135M Q8_0 GGUF (`testdata/weights.rs`): golden coder
//! fingerprints, round trips through find and decode, dropped bytes, and batched logits
//! (docs/architecture.md#validation); the logit fingerprints are likely-engine-validation's. Ignored
//! by default, as they need the download; CI runs them natively and under wasmtime, as the drift
//! check.

use likely_engine::{End, Model};

#[path = "../../testdata/batched.rs"]
mod batched;
#[path = "../../testdata/codec.rs"]
mod codec;
#[path = "../../testdata/weights.rs"]
mod weights;
use codec::{TEXT, decode, find};

/// Two fixed addresses decoded at a cap: tokens, end and coder fingerprint. They change only with
/// the engine's numerics (then it's a new edition, docs/architecture.md#editions), the
/// coder or the weights. The first is a text's (`likely encode`); random
/// addresses run to the cap, as the second does.
const CODER: [(&str, usize, usize, End, u32); 2] = [
    ("1fgprejcsiirv", 256, 8, End::Eot, 0xb891_4866),
    ("vutsrqponmlkjihg", 64, 64, End::Cap, 0xdf91_4161),
];

fn model() -> &'static dyn Model {
    weights::model()
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn coder_fingerprints() {
    let m = model();
    for (address, cap, tokens, end, fp) in CODER {
        let mut dec = m.decoder(cap).unwrap();
        let d = decode(&mut dec, address);
        let n = dec.tokens();
        assert_eq!(
            (n, d.end, d.fingerprint.0),
            (tokens, end, fp),
            "{address}: {n} tokens, {:?}, {}",
            d.end,
            d.fingerprint
        );
    }
}

/// Find, then decode the address found: the same text, ending at end-of-text unless at the cap,
/// and find's address is the document's shortest. Returns the text's tokens.
fn round_trip(m: &dyn Model, cap: usize, text: &str) -> usize {
    let found = find(m, cap, text, 64);
    assert!(!found.dropped, "{text:?}");
    let d = decode(&mut m.decoder(cap).unwrap(), &found.address.to_string());
    assert_eq!(d.bytes, text.as_bytes(), "{text:?}");
    let end = if found.tokens == cap {
        End::Cap
    } else {
        End::Eot
    };
    assert_eq!(d.end, end, "{text:?}");
    assert_eq!(d.shortest, found.address, "{text:?}");
    found.tokens
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn round_trips() {
    let m = model();
    assert_eq!(round_trip(m, 256, ""), 0);
    round_trip(
        m,
        256,
        "Ünïcödé: 日本語のテキスト, Ελληνικά, Кириллица, emoji 🦀🌍 and math ∑∫√.",
    );
    round_trip(
        m,
        256,
        "qzx vbnm,,, 0x3f!! ~~kjhg 9 9 9 ## zzZZzz\tµ§ ¿qué? )))((( xkcd",
    );
    // Then exactly at the cap: no end-of-text.
    let n = round_trip(m, 256, TEXT);
    assert_eq!(round_trip(m, n, TEXT), n);
}

/// Bytes no token has (0x04 here, and 0xf1, the lead byte of a plane-4 character) are dropped,
/// find says so, and the address opens the text without them.
#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn dropped_bytes() {
    let m = model();
    let text = "a\u{4}b \u{40000}c";
    let found = find(m, 256, text, 64);
    assert!(found.dropped);
    let d = decode(&mut m.decoder(256).unwrap(), &found.address.to_string());
    let kept: Vec<u8> = text.bytes().filter(|&b| b != 0x04 && b != 0xf1).collect();
    assert_eq!((d.bytes, d.end), (kept, End::Eot));
    assert_eq!(d.shortest, found.address);
}

/// Batched logits equal one-token steps bit for bit on the real model, whose matrices take
/// several tiles per batch (`kernels::matmul`): batch sizes 1, 2, odd and full over 40 tokens of
/// [`TEXT`], so batches cross one another's boundaries.
#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn batched_matches_steps() {
    let m = model();
    let mut tokens = vec![0];
    m.tokenizer().encode(TEXT, &mut tokens);
    tokens.truncate(40);
    let full = likely_engine::Encoder::BATCH;
    batched::assert_batched_matches(m, &tokens, &[1, 2, 7, full]);
}
