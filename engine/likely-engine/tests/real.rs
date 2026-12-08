//! The dev edition's 135M Q8_0 GGUF (`testdata/weights.rs`): golden logit and coder fingerprints,
//! and round trips through find and decode (docs/spec/validation.md#tests). Ignored by default, as
//! they need the download; CI runs them natively and under wasmtime, as the drift check.

use likely_engine::{End, Model, Serial, fingerprint, open};

#[path = "../../testdata/codec.rs"]
mod codec;
#[path = "../../testdata/weights.rs"]
mod weights;
use codec::{TEXT, decode, find};

/// The logit fingerprint over 256 greedy steps from token 0, and the last token: changes only with
/// the engine's numerics (then it's a new edition, docs/spec/editions.md#what-an-edition-is) or the
/// weights.
const LOGITS_256: (u32, u32) = (0x0ba8_bea3, 260);

/// Two fixed addresses decoded at a cap: tokens, end and coder fingerprint. They change as
/// [`LOGITS_256`] does, or with the coder. The first is a text's (`likely encode`); random
/// addresses run to the cap, as the second does.
const CODER: [(&str, usize, usize, End, u32); 2] = [
    ("1fgprejcsiirv", 256, 8, End::Eot, 0xb891_4866),
    ("vutsrqponmlkjihg", 64, 64, End::Cap, 0xdf91_4161),
];

fn model() -> Box<dyn Model<'static>> {
    open(weights::gguf()).unwrap()
}

/// Threads, each a contiguous share of the jobs (natively: WASM is one thread,
/// docs/decisions/0020-wasm-single-thread.md; the order of the jobs is checked in `tiny.rs`).
#[cfg(not(target_family = "wasm"))]
struct Threads;

#[cfg(not(target_family = "wasm"))]
impl Threads {
    const N: usize = 4;
}

#[cfg(not(target_family = "wasm"))]
impl likely_engine::Parallel for Threads {
    fn threads(&self) -> usize {
        Self::N
    }
    fn for_each(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
        std::thread::scope(|s| {
            for t in 0..Self::N {
                s.spawn(move || (n * t / Self::N..n * (t + 1) / Self::N).for_each(f));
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
        assert_eq!((fp.0, last), LOGITS_256, "{} threads", Threads::N);
    }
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
    assert_eq!(round_trip(&*m, 256, ""), 0);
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
    // Then exactly at the cap: no end-of-text.
    let n = round_trip(&*m, 256, TEXT);
    assert_eq!(round_trip(&*m, n, TEXT), n);
}

/// Batched logits equal one-token steps bit for bit on the real model, whose matrices take
/// several tiles per batch (`kernels::matmul`): batch sizes 1, 2, odd and full over 40 tokens of
/// [`TEXT`], so batches cross one another's boundaries; natively also on threads.
#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn batched_matches_steps() {
    let m = model();
    let vocab = m.cfg().vocab;
    let mut tokens = vec![0];
    m.tokenizer().unwrap().encode(TEXT, &mut tokens);
    tokens.truncate(40);
    let mut st = m.state(tokens.len());
    let mut want = Vec::new();
    for &t in &tokens {
        want.extend(st.step(t, &Serial).iter().map(|v| v.to_bits()));
    }
    #[cfg(not(target_family = "wasm"))]
    let pars: [&dyn likely_engine::Parallel; 2] = [&Serial, &Threads];
    #[cfg(target_family = "wasm")]
    let pars: [&dyn likely_engine::Parallel; 1] = [&Serial];
    for batch in [1, 2, 7, likely_engine::Encoder::BATCH] {
        let mut bst = m.batched_state(tokens.len(), batch);
        for par in pars {
            bst.reset();
            let mut got = Vec::new();
            for chunk in tokens.chunks(batch) {
                got.extend(bst.step_batch(chunk, par).iter().map(|v| v.to_bits()));
            }
            assert!(got == want, "batch {batch}");
        }
    }
    assert_eq!(want.len(), tokens.len() * vocab);
}
