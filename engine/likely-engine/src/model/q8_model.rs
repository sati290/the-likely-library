//! The Q8_0 path's model: F32 norms, every matrix Q8_0.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use super::q8_state::Q8State;
use super::weights::{Weights, tokenizer};
use super::{Config, Model, State, sealed::Sealed};
use crate::gguf::{Error, GGML_TYPE_Q8_0, Gguf};
use crate::tokenizer::Tokenizer;

/// The Q8_0 path: a handle on its weights and tokenizer, shared by every [`Q8State`] made from it.
#[derive(Clone)]
pub(crate) struct Q8Model<'a>(pub(super) Arc<Q8Weights<'a>>);

/// What a [`Q8Model`] shares: never changed after loading, so any number of states can step at once.
pub(crate) struct Q8Weights<'a> {
    pub cfg: Config,
    /// f16 → f32 for every bit pattern (the Q8_0 block scales).
    pub f16: Box<crate::f16::Table>,
    pub inv_freq: Vec<f64>,
    pub w: Weights<'a>,
    /// `None` only with the `validation` feature (`weights::tokenizer`).
    pub tokenizer: Option<Arc<Tokenizer>>,
}

impl<'a> Q8Model<'a> {
    /// The weights borrow the GGUF buffer.
    pub fn open(g: &Gguf<'a>) -> Result<Self, Error> {
        let cfg = Config::from_gguf(g)?;
        Ok(Q8Model(Arc::new(Q8Weights {
            f16: crate::f16::table(),
            inv_freq: cfg.inv_freq(),
            w: Weights::load(g, &cfg, GGML_TYPE_Q8_0)?,
            tokenizer: tokenizer(g, &cfg)?,
            cfg,
        })))
    }
}

impl<'a> Sealed<'a> for Q8Model<'a> {
    fn config(&self) -> &Config {
        &self.0.cfg
    }
    fn shared_tokenizer(&self) -> Option<&Tokenizer> {
        self.0.tokenizer.as_deref()
    }
    fn new_state(&self, max_ctx: usize, batch: usize) -> Box<dyn State + 'a> {
        Box::new(Q8State::new(self.clone(), max_ctx, batch))
    }
}

impl<'a> Model<'a> for Q8Model<'a> {
    fn name(&self) -> &'static str {
        "Q8_0"
    }
}
