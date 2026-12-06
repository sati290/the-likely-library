//! The Likely Library's engine: the forward pass and the arithmetic coder (and, from Phase 2, the
//! tokenizer), compiled natively and to WASM. How it computes: `docs/DESIGN-ENGINE.md`.

#![no_std]
// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]

extern crate alloc;

use alloc::boxed::Box;

pub mod coder;
pub mod f16;
pub mod gguf;
pub mod kernels;
pub mod math;
pub mod model;
pub mod par;
pub mod reference;
pub mod tokenizer;

pub use model::{Config, Engine};
pub use par::{Parallel, Serial};
pub use reference::Reference;

/// A forward pass, one token per call: the Q8_0 [`Engine`] or the f32 [`Reference`] path.
pub trait Forward {
    fn cfg(&self) -> &Config;
    /// Which path, for reports.
    fn name(&self) -> &'static str;
    /// Runs `token` at the next position and returns the logits for the one after it.
    fn step(&mut self, token: u32, par: &dyn Parallel) -> &[f32];
    /// Forget the document: the next token is at position 0.
    fn reset(&mut self);
}

/// The forward pass for a GGUF: the f32 [`Reference`] path if its token embedding is F32 (native
/// only, for validation), otherwise the Q8_0 [`Engine`]; a KV cache for `max_ctx` positions.
pub fn open<'a>(g: &gguf::Gguf<'a>, max_ctx: usize) -> Result<Box<dyn Forward + 'a>, gguf::Error> {
    let embd = g
        .tensor("token_embd.weight")
        .ok_or(gguf::Error::Missing("token_embd.weight"))?;
    Ok(if embd.ty == gguf::GGML_TYPE_F32 {
        Box::new(Reference::new(g, max_ctx)?)
    } else {
        Box::new(Engine::new(g, max_ctx)?)
    })
}

/// The engine's version, as recorded in an edition.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 32-bit FNV-1a over whole 32-bit words (DESIGN-ENGINE.md, *Validation*: the logit fingerprint XORs in
/// each logit's bit pattern).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fnv(pub u32);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0x811c_9dc5)
    }
}

/// The fingerprint as text: 8 hex digits.
impl core::fmt::Display for Fnv {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{:08x}", self.0)
    }
}

impl Fnv {
    pub fn word(&mut self, w: u32) {
        self.0 = (self.0 ^ w).wrapping_mul(0x0100_0193);
    }
    pub fn floats(&mut self, xs: &[f32]) {
        for x in xs {
            self.word(x.to_bits());
        }
    }
}

/// Index of the largest logit, the lowest index on ties.
pub fn argmax(x: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in x.iter().enumerate() {
        if v > x[best] {
            best = i;
        }
    }
    best
}

/// The logit fingerprint (DESIGN-ENGINE.md, *Validation*): from a reset, `steps` greedy steps from
/// token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits. Returns it and the last
/// token chosen.
pub fn fingerprint(m: &mut dyn Forward, steps: usize, par: &dyn Parallel) -> (Fnv, u32) {
    m.reset();
    let mut fp = Fnv::default();
    let mut t = 0u32;
    for _ in 0..steps {
        let l = m.step(t, par);
        fp.floats(l);
        t = argmax(l) as u32;
    }
    (fp, t)
}
