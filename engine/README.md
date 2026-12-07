# Engine

The Rust engine: how to build and test it, and the bench page. How it works:
[docs/spec/engine.md](../docs/spec/engine.md).

## Building and testing

From `engine/`. Development tools, pinned: the Rust toolchain in `rust-toolchain.toml` (rustup
installs it with its targets), and **wasmtime** at the version CI pins (`WASMTIME_VERSION` in
`.github/workflows/engine.yml`; `cargo install wasmtime-cli --locked --version <that>`), the
runner for the WASM tests (`.cargo/config.toml`). CI (`.github/workflows/engine.yml`) runs all of
the following on every pull request that changes `engine/` or the workflow; its `engine` job, the
one for branch protection to require, passes on pull requests that change neither:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo clippy -p likely-engine --all-targets -- -D warnings               # without `validation`
cargo build --release                                                    # native, `likely`
cargo build --release --target wasm32-unknown-unknown -p likely-wasm     # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo build --release \
    --target wasm32-unknown-unknown -p likely-wasm --target-dir target/simd
cargo test --release                                                     # native
cargo test --release -p likely-engine --test codec                       # without `validation`
cargo test --release -p likely-engine --features validation --target wasm32-wasip1   # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo test --release -p likely-engine \
    --features validation --target wasm32-wasip1 --target-dir target/simd           # WASM, SIMD128
```

Natively the kernel tests compare `scalar` with itself; built with SIMD128 they compare the real
SIMD kernels.

The tokenizer vector tests need the real GGUF (from `$LIKELY_GGUF`, or `.cache/weights/` in the
repo), so they are ignored by default:

```sh
cargo test --release -p likely-engine --features validation --test tokenizer -- --ignored
```

## Bench page and WASM runner

The spike's WASM build, run outside the browser (Deno) and in browsers (the bench page). Raw
`extern "C"` exports from `likely-wasm`; Phase 3 moves to `wasm-bindgen` and a worker.

Build both kernels' versions (from `engine/`):

```sh
cargo build --release --target wasm32-unknown-unknown -p likely-wasm                       # scalar
RUSTFLAGS="-C target-feature=+simd128" cargo build --release --target wasm32-unknown-unknown \
    -p likely-wasm --target-dir target/simd                                                 # SIMD128
```

Deno (WASM outside a browser; `W` is `.cache/weights/SmolLM2-135M-Q8_0.gguf`):

```sh
deno run --allow-read web/run.js target/simd/wasm32-unknown-unknown/release/likely_wasm.wasm $W fingerprint 4096
deno run --allow-read web/run.js target/simd/wasm32-unknown-unknown/release/likely_wasm.wasm $W bench
```

Browsers: `python engine/web/serve.py`, then <http://127.0.0.1:8766/>. It serves this folder, the
GGUFs from `.cache/weights/` and both WASM builds, cross-origin isolated (COOP/COEP). The page runs
the same fingerprint and bench as `run.js` and shows WASM memory.

The fingerprint is greedy from token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits:
the same as `likely fingerprint` natively, so the three must print the same value.
