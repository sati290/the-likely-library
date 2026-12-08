//! The F32 path's model (native only, for validation): every tensor F32.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use super::f32_state::F32State;
use super::weights::{Weights, tokenizer};
use super::{Config, Model, State, sealed::Sealed};
use crate::gguf::{Error, GGML_TYPE_F32, Gguf};
use crate::tokenizer::Tokenizer;

/// The F32 path: a handle on its weights and tokenizer, shared by every [`F32State`] made from it.
#[derive(Clone)]
pub(crate) struct F32Model<'a>(pub(super) Arc<F32Weights<'a>>);

/// What an [`F32Model`] shares: never changed after loading.
pub(crate) struct F32Weights<'a> {
    pub cfg: Config,
    pub inv_freq: Vec<f64>,
    pub w: Weights<'a>,
    /// `None` only with the `validation` feature (`weights::tokenizer`).
    pub tokenizer: Option<Arc<Tokenizer>>,
}

impl<'a> F32Model<'a> {
    /// The weights borrow the GGUF buffer.
    pub fn open(g: &Gguf<'a>) -> Result<Self, Error> {
        let cfg = Config::from_gguf(g)?;
        Ok(F32Model(Arc::new(F32Weights {
            inv_freq: cfg.inv_freq(),
            w: Weights::load(g, &cfg, GGML_TYPE_F32)?,
            tokenizer: tokenizer(g, &cfg)?,
            cfg,
        })))
    }
}

impl<'a> Sealed<'a> for F32Model<'a> {
    fn config(&self) -> &Config {
        &self.0.cfg
    }
    fn shared_tokenizer(&self) -> Option<&Tokenizer> {
        self.0.tokenizer.as_deref()
    }
    fn new_state(&self, max_ctx: usize, batch: usize) -> Box<dyn State + 'a> {
        Box::new(F32State::new(self.clone(), max_ctx, batch))
    }
}

impl<'a> Model<'a> for F32Model<'a> {
    fn name(&self) -> &'static str {
        "F32"
    }
}
