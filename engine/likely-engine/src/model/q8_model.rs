//! The Q8_0 path's model: F32 norms, every matrix Q8_0.

use alloc::boxed::Box;
use alloc::sync::Arc;

use super::q8_state::Q8State;
use super::weights::Shared;
use super::{Model, State, sealed::Sealed};
use crate::Error;

/// The Q8_0 path: a handle on what its states share.
#[derive(Clone)]
pub(crate) struct Q8Model(pub(super) Arc<Shared>);

impl Sealed for Q8Model {
    fn shared(&self) -> &Shared {
        &self.0
    }
    fn new_state(&self, max_ctx: usize, batch: usize) -> Result<Box<dyn State>, Error> {
        Ok(Box::new(Q8State::new(self.clone(), max_ctx, batch)?))
    }
}

impl Model for Q8Model {
    fn name(&self) -> &'static str {
        "Q8_0"
    }
}
