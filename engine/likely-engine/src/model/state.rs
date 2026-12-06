//! The [`State`] trait: one document's forward pass.

use super::sealed::SealedState;
use crate::par::Parallel;

/// One document's forward pass, made by a model (public with the `validation` feature, as
/// `Model::state`; otherwise inside every decoder and encoder). It owns a handle on its model's
/// weights, its KV cache, its position and its scratch, so it can't be stepped with anything else.
pub trait State: Send + SealedState {
    /// Runs `token` at the next position and returns the logits for the one after it.
    fn step(&mut self, token: u32, par: &dyn Parallel) -> &[f32];

    /// Forgets the document: the next token is at position 0.
    fn reset(&mut self);

    /// [`State::step`], calling `trace` with each intermediate tensor's name, its layer and its
    /// values; `None` on a path that can't trace (the F32 path).
    #[cfg(feature = "validation")]
    fn step_traced(
        &mut self,
        token: u32,
        par: &dyn Parallel,
        trace: &mut dyn FnMut(&str, usize, &[f32]),
    ) -> Option<&[f32]> {
        let _ = (token, par, trace);
        None
    }
}
