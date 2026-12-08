# 0033. The drift check runs in CI's existing test steps

Status: accepted (2026-12-08) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the real-model checks are `#[ignore]`d Rust tests (`likely-engine/tests/real.rs`),
and CI's `check` job runs its test steps with `--include-ignored`, natively and under wasmtime
(scalar and SIMD128), on the GGUF downloaded from R2 and cached with the edition record that pins
its hash. The golden values are constants in the test, as the tiny model's are.

**Why:**
- No second build: the test binaries the job already builds run the checks, so the cost is the
  tests' run time (about a minute under wasmtime, scalar) and a cached download.
- One place for each golden value, checked by the same code natively and in WASM.

**Rejected:**
- **A separate CI job:** it would build the engine and both WASM builds a second time.
- **Deno and `engine/web/run.js`:** another runtime to install, for spike code that Phase 3
  replaces (`wasm-bindgen` and a worker); wasmtime already runs the WASM tests. Browsers are
  checked in Phase 3.
- **A golden file shared by shell steps and tests:** only needed while a non-Rust runner reads the
  values.
