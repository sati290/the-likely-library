//! The Likely Library's engine: the forward pass, the arithmetic coder and the tokenizer, compiled
//! natively and to WASM. The rules it keeps: `docs/architecture.md#determinism`.
//!
//! The API: stream a GGUF in with a [`Loader`], which opens it as a [`Model`] (or [`open`] one
//! already in memory), then make [`Decoder`]s and [`Encoder`]s from it, which take and give
//! [`Address`]es. With the
//! `validation` feature (the CLI, the tests and the bench build; never the app), also the raw
//! forward pass (`Model::state`, `State`), the logit fingerprint, and the GGUF parser, coder and
//! tokenizer as modules.

#![no_std]
#![forbid(unsafe_code)]
// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]

extern crate alloc;

mod codec;
#[cfg(feature = "validation")]
pub mod coder;
#[cfg(not(feature = "validation"))]
mod coder;
mod error;
mod f16;
#[cfg(feature = "validation")]
pub mod gguf;
#[cfg(not(feature = "validation"))]
mod gguf;
mod kernels;
mod load;
mod math;
mod model;
#[cfg(feature = "validation")]
pub mod tokenizer;
#[cfg(not(feature = "validation"))]
mod tokenizer;

pub use codec::{CAP, Decoder, EOT, Encoder, End, Found, Token};
pub use coder::Address;
pub use error::Error;
pub use load::{Loader, Sha256, open};
pub use model::Model;
#[cfg(feature = "validation")]
pub use model::{Config, State};

/// `n` zeros, or [`Error::Memory`] if they can't be allocated: a decoder's or encoder's buffers,
/// so that a device short of memory for find's slot keeps the open document
/// (docs/decisions/0052-only-find-slot-fallible.md). `resize` writes the zeros, since the engine has
/// no `unsafe` for `alloc_zeroed` (docs/decisions/0035-no-unsafe-engine.md).
pub(crate) fn zeros<T: Clone + Default>(n: usize) -> Result<alloc::vec::Vec<T>, Error> {
    let mut v = alloc::vec::Vec::new();
    v.try_reserve_exact(n).map_err(|_| Error::Memory)?;
    v.resize(n, T::default());
    Ok(v)
}

/// 32-bit FNV-1a over whole 32-bit words (docs/architecture.md#validation: the logit fingerprint XORs in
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

/// The logit fingerprint (docs/architecture.md#validation): from a reset of `st`, `steps` greedy steps from
/// token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits. Returns it and the last
/// token chosen.
#[cfg(feature = "validation")]
pub fn fingerprint(st: &mut dyn State, steps: usize) -> (Fnv, u32) {
    st.reset();
    let mut fp = Fnv::default();
    let mut t = 0u32;
    for _ in 0..steps {
        let l = st.step(t);
        fp.floats(l);
        t = coder::argmax(l) as u32;
    }
    (fp, t)
}

#[cfg(test)]
mod tests {
    #[test]
    fn zeros_fails_as_memory() {
        assert_eq!(super::zeros::<u8>(usize::MAX), Err(super::Error::Memory));
        assert_eq!(super::zeros::<f32>(3).unwrap(), [0.0; 3]);
    }
}
