//! The Likely Library's engine: the forward pass, the arithmetic coder and the tokenizer, compiled
//! natively and to WASM. How it computes: `docs/spec/engine.md`.
//!
//! The API: stream a GGUF in with [`Load`], [`open`] it as a [`Model`], then make [`Decoder`]s and [`Encoder`]s from it. With
//! the `validation` feature (the CLI, the tests and the bench build; never the app), also the raw
//! forward pass (`Model::state`, `State`), the logit fingerprint and the GGUF parser.

#![no_std]
#![forbid(unsafe_code)]
// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]

extern crate alloc;

mod codec;
pub mod coder;
mod error;
pub mod f16;
#[cfg(feature = "validation")]
pub mod gguf;
#[cfg(not(feature = "validation"))]
mod gguf;
pub mod kernels;
mod load;
pub mod math;
mod model;
pub mod par;
pub mod tokenizer;

pub use codec::{CAP, Decoder, EOT, Encoder, End, Found, Token};
pub use error::Error;
pub use load::{Load, Loaded};
#[cfg(feature = "validation")]
pub use model::{Config, State};
pub use model::{Model, open};
pub use par::{Parallel, Serial};

/// The engine's version, as recorded in an edition.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 32-bit FNV-1a over whole 32-bit words (docs/spec/validation.md#tools: the logit fingerprint XORs in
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

/// The logit fingerprint (docs/spec/validation.md#tools): from a reset of `st`, `steps` greedy steps from
/// token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits. Returns it and the last
/// token chosen.
#[cfg(feature = "validation")]
pub fn fingerprint(st: &mut dyn State, steps: usize, par: &dyn Parallel) -> (Fnv, u32) {
    st.reset();
    let mut fp = Fnv::default();
    let mut t = 0u32;
    for _ in 0..steps {
        let l = st.step(t, par);
        fp.floats(l);
        t = argmax(l) as u32;
    }
    (fp, t)
}
