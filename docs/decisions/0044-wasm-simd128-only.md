# 0044. The browser's WASM is SIMD128 only, set in the repo

Status: accepted (2026-12-09) · Topic: engine · Supersedes: —

**Decision:** the engine's browser build (`wasm32-unknown-unknown`) has one variant, with the
SIMD128 kernels, and no scalar fallback. SIMD128 is turned on for that target in
`engine/.cargo/config.toml`, and `likely-wasm` refuses to compile for it without SIMD128. The scalar kernels stay, for native builds, and
are still tested in WASM under wasmtime (`wasm32-wasip1`).

**Why:**
- Every browser the app targets has SIMD128: Chrome 91, Firefox 89, Safari 16.4 and later.
- The build is part of the edition ([architecture.md#editions](../architecture.md#editions)): the
  setting that picks its kernels belongs in the repo. A `RUSTFLAGS` in the environment replaces
  the config's, so the compile-time check is what makes a scalar build impossible.
- One build to ship, test across browsers and keep bit-identical, instead of two.

**Rejected:**
- **A scalar fallback, picked by feature detection:** a second binary to host, test and keep
  identical, for browsers too old to matter. The scalar and SIMD128 kernels give the same bits, so
  it could be added later without a new edition.
- **SIMD128 by `RUSTFLAGS`** (as in the spike): a build without it still succeeds, silently scalar.
