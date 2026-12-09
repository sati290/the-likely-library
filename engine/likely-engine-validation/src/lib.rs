//! The engine checked against llama.cpp (docs/architecture.md#validation): the reference files, the
//! logit comparison, bits per token as llama-perplexity computes them, and token 0's traces. Used
//! by the CLI (`likely logits`, `compare`, `ppl`, `trace`) and by this crate's tests; never by the
//! app. Why a crate of its own: docs/decisions/0039-validation-crate.md.

#![forbid(unsafe_code)]

pub mod compare;
pub mod files;
pub mod ppl;
pub mod trace;
