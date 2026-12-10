//! A model loaded from a GGUF (docs/architecture.md#contracts): [`open`] picks the path for the file, Q8_0 or
//! F32, and returns it as a [`Model`] that owns the file; the paths themselves stay private. A model makes decoders
//! and encoders (and, with the `validation` feature, raw [`State`]s), each of which owns what it
//! uses: a handle on the model's weights, its KV cache and the tokenizer.

mod config;
#[cfg(feature = "validation")]
mod f32_model;
#[cfg(feature = "validation")]
mod f32_state;
mod q8_model;
mod q8_state;
mod state;
mod weights;

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

pub use config::Config;
pub use state::State;

use crate::Sha256;
use crate::codec::{Decoder, Encoder};
use crate::error::Error;
use crate::gguf::{GGML_TYPE_F32, GGML_TYPE_Q8_0, Gguf};
#[cfg(feature = "validation")]
use crate::tokenizer::Tokenizer;
#[cfg(feature = "validation")]
use f32_model::F32Model;
use q8_model::Q8Model;
use weights::{Shared, Weights, tokenizer};

/// Opens a model from a GGUF file's bytes, which it then owns, and their hash: the Q8_0 path, or,
/// with the `validation` feature, the F32 path if its token embedding is F32 (without it, an F32
/// file is [`Error::Unsupported`]: its addresses aren't the edition's). The one place the path is
/// chosen; the weights are read in place, never copied.
pub(crate) fn open(file: Vec<u8>, sha256: Sha256) -> Result<Box<dyn Model>, Error> {
    let g = Gguf::parse(&file)?;
    let embd = g.tensor("token_embd.weight").ok_or(Error::Unsupported)?;
    let f32 = embd.ty == GGML_TYPE_F32;
    if f32 && cfg!(not(feature = "validation")) {
        return Err(Error::Unsupported);
    }
    let cfg = Config::from_gguf(&g)?;
    let ty = if f32 { GGML_TYPE_F32 } else { GGML_TYPE_Q8_0 };
    let layout = Weights::load(&g, &cfg, ty)?;
    let tokenizer = tokenizer(&g, &cfg)?;
    let shared = Arc::new(Shared {
        inv_freq: cfg.inv_freq(),
        w: Weights::new(file, layout),
        tokenizer,
        cfg,
        sha256,
    });
    #[cfg(feature = "validation")]
    if f32 {
        return Ok(Box::new(F32Model(shared)));
    }
    Ok(Box::new(Q8Model(shared)))
}

/// What's loaded from a GGUF: the file, its weights and tokenizer, never changed after loading and
/// shared by every decoder and encoder made from it (which keep them alive: the model itself can
/// go). Implemented only by the engine's paths.
pub trait Model: Send + Sync + sealed::Sealed {
    /// Which path, for reports: `Q8_0` or `F32`.
    fn name(&self) -> &'static str;

    /// The file's SHA-256, to check against the edition's.
    fn sha256(&self) -> Sha256 {
        self.shared().sha256
    }

    /// A decoder for documents of at most `cap` tokens, with its own KV cache for them (allocated
    /// here, once). [`Error::Cap`] unless 1 ≤ `cap` ≤ the context the model was trained for;
    /// [`Error::Memory`] if the cache can't be allocated.
    fn decoder(&self, cap: usize) -> Result<Decoder, Error> {
        check_cap(&self.shared().cfg, cap)?;
        Ok(Decoder::new(self.new_state(cap, 1)?, cap))
    }

    /// An encoder for texts of at most `cap` tokens, as [`Model::decoder`].
    fn encoder(&self, cap: usize) -> Result<Encoder, Error> {
        check_cap(&self.shared().cfg, cap)?;
        Ok(Encoder::new(
            self.new_state(cap, Encoder::BATCH.min(cap))?,
            cap,
        ))
    }

    /// The GGUF file's bytes, to parse beside the model.
    #[cfg(feature = "validation")]
    fn file(&self) -> &[u8] {
        &self.shared().w.file
    }

    /// The model's shape.
    #[cfg(feature = "validation")]
    fn config(&self) -> &Config {
        &self.shared().cfg
    }

    /// The tokenizer.
    #[cfg(feature = "validation")]
    fn tokenizer(&self) -> &Tokenizer {
        &self.shared().tokenizer
    }

    /// The raw forward pass: a new state at position 0, with a KV cache for `max_ctx` positions,
    /// one token at a time.
    #[cfg(feature = "validation")]
    fn state(&self, max_ctx: usize) -> Box<dyn State> {
        self.new_state(max_ctx, 1).expect("memory for the state")
    }

    /// [`Model::state`] taking batches of up to `batch` tokens (`State::step_batch`).
    #[cfg(feature = "validation")]
    fn batched_state(&self, max_ctx: usize, batch: usize) -> Box<dyn State> {
        self.new_state(max_ctx, batch)
            .expect("memory for the state")
    }
}

fn check_cap(cfg: &Config, cap: usize) -> Result<(), Error> {
    if cap == 0 || cap > cfg.ctx_train {
        return Err(Error::Cap);
    }
    Ok(())
}

/// What every path provides to [`Model`]'s and [`State`]'s methods, out of reach outside the
/// crate: no other type can be a `Model` or a `State`.
pub(crate) mod sealed {
    use alloc::boxed::Box;

    use super::State;
    use super::weights::Shared;
    use crate::Error;
    use crate::tokenizer::Tokenizer;

    pub trait Sealed {
        fn shared(&self) -> &Shared;
        /// Scratch for `batch` tokens at once (at least 1); [`Error::Memory`] if the state can't be
        /// allocated.
        fn new_state(&self, max_ctx: usize, batch: usize) -> Result<Box<dyn State>, Error>;
    }

    pub trait SealedState {
        /// The tokenizer of the model the state was made from.
        fn tokenizer(&self) -> &Tokenizer;
    }
}
