# Phase 2: final review of the engine

Remaining work only: the engine, the validation crate and the CLI are built
([architecture.md#components](../architecture.md#components)), with the drift check in CI and the
dev edition's GGUF in R2.

## Why

Phase 3 builds the worker and the `wasm-bindgen` API on the engine API, and Phase 6 freezes the
numerics behind it. An API that changes after the browser phases depend on it costs a rewrite of
the worker protocol; a gap in validation found after the freeze costs an edition. This is the last
cheap moment to look at both.

## Tasks

- [ ] **The engine API** (`likely-engine`'s public items, [architecture.md#contracts](../architecture.md#contracts)):
  `Load`/`Loaded`, `open`/`Model`, `Decoder`, `Encoder`, `Token`, `End`, `Found`, `CAP`, `EOT`,
  `Error`, and the public modules (`coder`, `f16`, `kernels`, `math`, `tokenizer`). Check that each
  is needed by a caller outside the crate, that names and errors read well from the worker's side,
  and that the `validation` feature gates everything the app must not see (`gguf`, `State`,
  `Config`, the fingerprint).
- [ ] **The CLI** (`likely-cli`): commands, arguments, output and exit codes; `decode` and
  `encode` are what Phase 6 publishes for checking an address offline, so their interface is the
  one to get right.
- [ ] **Validation map:** a table of what is tested where (tiny model, real model, native, wasmtime
  scalar and SIMD128, CI or local only, against llama.cpp), and the gaps that matter before
  Phase 3. Candidates to check: the encoder's edge cases (empty text, text at the cap, bytes no
  token has), `Load` fed in odd chunk sizes, every `Error` path reachable from the API.
- [ ] **Obsolete tests:** tests superseded by more complete ones (a case a later, wider test covers
  on the same model and platforms, a spike-era check a golden fingerprint now pins) go. Keep a test
  that is narrower but fails closer to the cause, or runs where the wider one doesn't (the tiny
  model in CI, without the `validation` feature, under wasmtime).
- [ ] Fix what the review finds, or move it to the brief of the phase that needs it; a choice
  between real alternatives gets an ADR.

## To decide

- Whether `coder`, `kernels`, `math` and `f16` stay public outside the `validation` feature, or
  only the codec types do.
- **The validation map:** whether it's needed after the review at all, and if so where it lives:
  [engine/README.md](../../engine/README.md) next to the test commands, the test files' doc
  comments, or nowhere (it goes with this brief). Not in architecture.md, which keeps only the
  principles of validation.

## Notes

- The validation crate's API (`compare`, `files`, `ppl`, `trace`) serves only the CLI and the tests
  ([0039](../decisions/0039-validation-crate.md)), so it isn't reviewed here.
- The WASM API (`likely-wasm`'s raw exports) is reviewed in Phase 3, where it's replaced
  ([3-wasm-and-worker.md](3-wasm-and-worker.md)).
