# 0039. The validation tools in a crate of their own; `validation` only gates

Status: accepted (2026-12-08) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the code that checks the engine against llama.cpp (the reference files' readers,
the logit comparison, bits per token as llama-perplexity computes them, token 0's traces) lives in
`likely-engine-validation`, a `std` crate the CLI uses, with the tests that need it: the spike's
criteria as local tests, and the logit fingerprints. The engine's `validation` feature stays, but
only to make parts of the engine available (the raw `State`, the F32 path, `step_traced`,
`fingerprint`, the `gguf` module); nothing the engine does depends on it. So a tokenizer the
engine can't read now fails `open` in every build (it used to be `None` with `validation`).

**Why:**
- The tests for the spike's criteria need the comparison code, which was in the `likely` binary,
  where tests can't import it. One crate gives the CLI and the tests the same code.
- The engine stays `no_std` and gains no code for the tools: log-softmax and perplexity need f64
  `exp` and `ln`, which `core` lacks.
- A feature that changes behaviour makes a test with it on say nothing about the app's build
  without it. Nothing needed the lenient tokenizer: every GGUF we run has a readable one.
- The CLI that Phase 6 publishes, so anyone can check an address, stays thin.

**Rejected:**
- A library target in `likely-cli`: the tools' code mixed with the published CLI, and the
  engine's tests far from it.
- The helpers in `likely-engine` under `validation`: `std` (or the `libm` crate) in a `no_std`
  crate for them, and more code behind the feature.
- No `validation` feature at all: `open` chooses the path at runtime, so the F32 path would ship
  in the app's WASM, and the raw `State` would be public to it.
- The logit fingerprints split by length between crates (the 1,024 in CI, the 4,096 local): all
  three are in `likely-engine-validation/tests/fingerprints.rs`, and CI skips the 4,096 one by name.

**Evidence:** the CLI's `logits`, `compare`, `ppl` and `trace` print the same as before, byte for
byte, on the reference files.
