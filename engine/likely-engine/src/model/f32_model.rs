//! The F32 path's model (native only, for validation): every tensor F32.

use alloc::boxed::Box;
use alloc::sync::Arc;

use super::f32_state::F32State;
use super::weights::Shared;
use super::{Model, State, sealed::Sealed};
use crate::Error;

/// The F32 path: a handle on what its states share.
#[derive(Clone)]
pub(crate) struct F32Model(pub(super) Arc<Shared>);

impl Sealed for F32Model {
    fn shared(&self) -> &Shared {
        &self.0
    }
    fn new_state(&self, max_ctx: usize, batch: usize) -> Result<Box<dyn State>, Error> {
        Ok(Box::new(F32State::new(self.clone(), max_ctx, batch)?))
    }
}

impl Model for F32Model {
    fn name(&self) -> &'static str {
        "F32"
    }
}
