//! A model loaded from a GGUF (ENGINE.md, *API*): [`open`] picks the path for the file, Q8_0 or
//! F32, and returns it as a [`Model`]; the paths themselves stay private. A model makes decoders
//! and encoders (and, with the `validation` feature, raw [`State`]s), each of which owns what it
//! uses: a handle on the model's weights, its KV cache and the tokenizer.

mod config;
mod f32_model;
mod f32_state;
mod q8_model;
mod q8_state;
mod state;
mod weights;

use alloc::boxed::Box;

pub use config::Config;
pub use state::State;

use crate::codec::{Decoder, Encoder};
use crate::error::Error;
use crate::gguf::{GGML_TYPE_F32, Gguf};
use crate::tokenizer::Tokenizer;
use f32_model::F32Model;
use q8_model::Q8Model;

/// Loads a model from a GGUF file's bytes: the F32 path if its token embedding is F32 (native
/// only, for validation), otherwise the Q8_0 path. The one place the path is chosen; the weights
/// borrow `gguf`, never copied.
pub fn open<'a>(gguf: &'a [u8]) -> Result<Box<dyn Model<'a> + 'a>, Error> {
    let g = Gguf::parse(gguf)?;
    let embd = g.tensor("token_embd.weight").ok_or(Error::Unsupported)?;
    Ok(if embd.ty == GGML_TYPE_F32 {
        Box::new(F32Model::open(&g)?)
    } else {
        Box::new(Q8Model::open(&g)?)
    })
}

/// What's loaded from a GGUF: the weights and the tokenizer, never changed after loading and shared
/// by every decoder and encoder made from it (which keep them alive: the model itself can go).
/// Implemented only by the engine's paths.
pub trait Model<'a>: Send + Sync + sealed::Sealed<'a> {
    /// Which path, for reports: `Q8_0` or `F32`.
    fn name(&self) -> &'static str;

    fn tokenizer(&self) -> &Tokenizer {
        self.shared_tokenizer()
    }

    /// A decoder for documents of at most `cap` tokens, with its own KV cache for them (allocated
    /// here, once). [`Error::Cap`] unless 1 ≤ `cap` ≤ the context the model was trained for.
    fn decoder(&self, cap: usize) -> Result<Decoder<'a>, Error> {
        check_cap(self.config(), cap)?;
        Ok(Decoder::new(
            self.new_state(cap),
            self.shared_tokenizer().clone(),
            cap,
        ))
    }

    /// An encoder for texts of at most `cap` tokens, as [`Model::decoder`].
    fn encoder(&self, cap: usize) -> Result<Encoder<'a>, Error> {
        check_cap(self.config(), cap)?;
        Ok(Encoder::new(
            self.new_state(cap),
            self.shared_tokenizer().clone(),
            cap,
        ))
    }

    /// The model's shape.
    #[cfg(feature = "validation")]
    fn cfg(&self) -> &Config {
        self.config()
    }

    /// The raw forward pass: a new state at position 0, with a KV cache for `max_ctx` positions.
    #[cfg(feature = "validation")]
    fn state(&self, max_ctx: usize) -> Box<dyn State + 'a> {
        self.new_state(max_ctx)
    }
}

fn check_cap(cfg: &Config, cap: usize) -> Result<(), Error> {
    if cap == 0 || cap > cfg.ctx_train {
        return Err(Error::Cap);
    }
    Ok(())
}

/// What every path provides to [`Model`]'s methods, out of reach outside the crate: no other type
/// can be a `Model`.
pub(crate) mod sealed {
    use alloc::boxed::Box;
    use alloc::sync::Arc;

    use super::{Config, State};
    use crate::tokenizer::Tokenizer;

    pub trait Sealed<'a> {
        fn config(&self) -> &Config;
        fn shared_tokenizer(&self) -> &Arc<Tokenizer>;
        fn new_state(&self, max_ctx: usize) -> Box<dyn State + 'a>;
    }
}
