//! The [`State`] trait: one document's forward pass.

use super::sealed::SealedState;
use crate::par::Parallel;

/// One document's forward pass, made by a model (public with the `validation` feature, as
/// `Model::state`; otherwise inside every decoder and encoder). It owns a handle on its model's
/// weights, its KV cache, its position and its scratch, so it can't be stepped with anything else.
pub trait State: Send + SealedState {
    /// Runs `token` at the next position and returns the logits for the one after it.
    fn step(&mut self, token: u32, par: &dyn Parallel) -> &[f32] {
        self.step_batch(&[token], par)
    }

    /// The most tokens [`State::step_batch`] takes at once, fixed when the state is made.
    fn batch(&self) -> usize;

    /// Runs `tokens` (1 to [`State::batch`]) at the next positions and returns each one's logits,
    /// one row of `vocab` per token: bit for bit what [`State::step`] on each in turn returns
    /// (docs/spec/editions.md#determinism-rules).
    fn step_batch(&mut self, tokens: &[u32], par: &dyn Parallel) -> &[f32];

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
