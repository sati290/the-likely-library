//! The Likely Library's engine: the forward pass (and, from Phase 2, the arithmetic coder and the
//! tokenizer), compiled natively and to WASM. How it computes: `docs/ENGINE.md`.

#![no_std]
// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]

extern crate alloc;

pub mod f16;
pub mod gguf;
pub mod kernels;
pub mod math;
pub mod model;
pub mod par;
pub mod reference;

pub use model::{Config, Engine};
pub use par::{Parallel, Serial};

/// The engine's version, as recorded in an edition.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 32-bit FNV-1a over whole 32-bit words (ENGINE.md, *Validation*: the logit fingerprint XORs in
/// each logit's bit pattern).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fnv(pub u32);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0x811c_9dc5)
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

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
