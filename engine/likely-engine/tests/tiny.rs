//! The forward pass on the tiny test model (`testdata/tiny.gguf`, written by `tools/tiny.py`):
//! against llama.cpp's logits on the same file, and its logit fingerprint, natively and in WASM
//! (ENGINE.md, *Validation*). Also its tokenizer, against llama.cpp's tokens for the same text.

use likely_engine::gguf::Gguf;
use likely_engine::tokenizer::Tokenizer;
use likely_engine::{
    Engine, EngineState, Fnv, Forward, Parallel, Serial, State, argmax, fingerprint,
};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");
/// llama.cpp's logits (`tools/reference.py tiny`), with their input tokens.
const INPUTS: &[u8] = include_bytes!("../../testdata/tiny.n32.inputs.npy");
const LOGITS: &[u8] = include_bytes!("../../testdata/tiny.n32.logits.npy");
/// The text whose tokens follow token 0 in `INPUTS`: `TINY_TEXT` in `tools/reference.py`.
const TEXT: &str = "The library holds every text there is, and each one has an address of its own.";

/// The logit fingerprint over 256 greedy steps from token 0: changes only with the engine's
/// numerics (then it's a new edition, ENGINE.md, *Validation*) or the tiny model.
const FINGERPRINT: (u32, u32) = (0x45f8_9c1e, 102);

#[path = "../../testdata/npy.rs"]
mod npy;

/// Jobs in reverse order, as if split over four threads: the bits must not change.
struct Reversed;

impl Parallel for Reversed {
    fn threads(&self) -> usize {
        4
    }
    fn for_each(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
        for i in (0..n).rev() {
            f(i);
        }
    }
}

fn engine() -> Engine<'static> {
    Engine::new(&Gguf::parse(GGUF).unwrap()).unwrap()
}

#[test]
fn shape() {
    let e = engine();
    let c = e.cfg();
    assert_eq!(
        (
            c.n_layer,
            c.dim,
            c.ffn,
            c.n_head,
            c.n_kv_head,
            c.head_dim,
            c.vocab
        ),
        (2, 64, 64, 2, 1, 32, 300)
    );
}

#[test]
fn matches_llama_cpp() {
    let inputs = npy::i32s(INPUTS);
    let golden = npy::f32s(LOGITS);
    let e = engine();
    let mut st = e.state(inputs.len());
    let vocab = e.cfg().vocab;
    assert_eq!(golden.len(), inputs.len() * vocab);
    for (i, (&t, want)) in inputs.iter().zip(golden.chunks_exact(vocab)).enumerate() {
        let got = e.step(&mut st, t as u32, &Serial);
        let delta = got
            .iter()
            .zip(want)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        // Measured: 1e-6 or less (the Q8_0 roundings all agree on this model).
        assert!(delta < 1e-3, "position {i}: max |Δlogit| {delta}");
        assert_eq!(argmax(got), argmax(want), "position {i}");
    }
}

/// The logit fingerprint over [`forced`]'s 256 tokens: changes as [`FINGERPRINT`] does.
const FORCED_FINGERPRINT: u32 = 0x37a9_76d9;

/// 256 tokens spread over the vocabulary (an LCG's high bits), fed in whatever the model
/// predicts: greedy decoding locks onto one token from step 1 on this model, so it reaches long
/// positions with only two distinct inputs.
fn forced(vocab: usize) -> Vec<u32> {
    let mut x = 1u32;
    (0..256)
        .map(|_| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 16) % vocab as u32
        })
        .collect()
}

/// The fingerprint over `tokens`, and the number of distinct top-1 predictions.
fn forced_run(
    e: &Engine,
    st: &mut EngineState,
    tokens: &[u32],
    par: &dyn Parallel,
) -> (u32, usize) {
    st.reset();
    let mut fp = Fnv::default();
    let mut top = std::collections::BTreeSet::new();
    for &t in tokens {
        let l = e.step(st, t, par);
        fp.floats(l);
        top.insert(argmax(l));
    }
    (fp.0, top.len())
}

#[test]
fn forced_fingerprint() {
    let e = engine();
    let mut st = e.state(256);
    let tokens = forced(e.cfg().vocab);
    // Guards against a sequence or model that stops exercising varied inputs and outputs.
    let inputs = tokens
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let (fp, top) = forced_run(&e, &mut st, &tokens, &Serial);
    assert!(inputs >= 128, "{inputs} distinct inputs");
    assert!(top >= 32, "{top} distinct predictions");
    assert_eq!(fp, FORCED_FINGERPRINT, "{fp:08x}");
    assert_eq!(
        forced_run(&e, &mut st, &tokens, &Reversed).0,
        FORCED_FINGERPRINT
    );
}

#[test]
fn golden_fingerprint() {
    let e = engine();
    let mut st = e.state(256);
    let (fp, last) = fingerprint(&e, &mut st, 256, &Serial);
    assert_eq!((fp.0, last), FINGERPRINT, "{:08x}", fp.0);
    // Again after a reset, and with the work split and run out of order.
    let (fp, last) = fingerprint(&e, &mut st, 256, &Reversed);
    assert_eq!((fp.0, last), FINGERPRINT);
}

/// The tokenizer from the tiny model's GGUF, checked in CI with no download (the real vocabulary's
/// vectors need the 135M GGUF: `tests/tokenizer.rs`).
#[test]
fn tokenizer_matches_llama_cpp() {
    let t = Tokenizer::from_gguf(&Gguf::parse(GGUF).unwrap()).unwrap();
    assert_eq!(t.n_tokens(), 300);
    assert_eq!(t.token_bytes(0), b"<|endoftext|>");
    let mut ids = Vec::new();
    t.encode(TEXT, &mut ids);
    // llama.cpp's tokens for TEXT, of which INPUTS keeps the first 31.
    let golden: Vec<u32> = npy::i32s(INPUTS)[1..].iter().map(|&i| i as u32).collect();
    assert_eq!(&ids[..golden.len()], golden);
    // The merges were used, and the bytes come back.
    assert!(ids.len() < TEXT.len(), "{} tokens", ids.len());
    assert_eq!(t.decode(&ids), TEXT.as_bytes());
}
