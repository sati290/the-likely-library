//! The forward pass on the tiny test model (`testdata/tiny.gguf`, written by `tools/tiny.py`):
//! against llama.cpp's logits on the same file, and its logit fingerprint, natively and in WASM
//! (ENGINE.md, *Validation*).

use likely_engine::gguf::Gguf;
use likely_engine::{Engine, Forward, Parallel, Serial, argmax, fingerprint};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");
/// llama.cpp's logits (`tools/reference.py tiny`), with their input tokens.
const INPUTS: &[u8] = include_bytes!("../../testdata/tiny.n32.inputs.npy");
const LOGITS: &[u8] = include_bytes!("../../testdata/tiny.n32.logits.npy");

/// The logit fingerprint over 256 greedy steps from token 0: changes only with the engine's
/// numerics (then it's a new edition, ENGINE.md, *Validation*) or the tiny model.
const FINGERPRINT: (u32, u32) = (0x45f8_9c1e, 102);

/// The 4-byte values of an `.npy` as `numpy.save` writes it (the header's length at bytes 8..10).
fn npy(b: &[u8]) -> impl Iterator<Item = [u8; 4]> + '_ {
    let start = 10 + u16::from_le_bytes([b[8], b[9]]) as usize;
    b[start..].as_chunks::<4>().0.iter().copied()
}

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

fn engine(max_ctx: usize) -> Engine<'static> {
    Engine::new(&Gguf::parse(GGUF).unwrap(), max_ctx).unwrap()
}

#[test]
fn shape() {
    let e = engine(1);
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
    let inputs: Vec<u32> = npy(INPUTS).map(|b| i32::from_le_bytes(b) as u32).collect();
    let golden: Vec<f32> = npy(LOGITS).map(f32::from_le_bytes).collect();
    let mut e = engine(inputs.len());
    let vocab = e.cfg().vocab;
    assert_eq!(golden.len(), inputs.len() * vocab);
    for (i, (&t, want)) in inputs.iter().zip(golden.chunks_exact(vocab)).enumerate() {
        let got = e.step(t, &Serial);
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

#[test]
fn golden_fingerprint() {
    let mut e = engine(256);
    let (fp, last) = fingerprint(&mut e, 256, &Serial);
    assert_eq!((fp.0, last), FINGERPRINT, "{:08x}", fp.0);
    // Again after a reset, and with the work split and run out of order.
    let (fp, last) = fingerprint(&mut e, 256, &Reversed);
    assert_eq!((fp.0, last), FINGERPRINT);
}
