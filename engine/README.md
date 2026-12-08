# Engine

The Rust engine: how to build and test it, and the bench page. How it works:
[docs/spec/engine.md](../docs/spec/engine.md).

## Building and testing

From `engine/`. Development tools, pinned: the Rust toolchain in `rust-toolchain.toml` (rustup
installs it with its targets), and **wasmtime** at the version CI pins (`WASMTIME_VERSION` in
`.github/workflows/engine.yml`; `cargo install wasmtime-cli --locked --version <that>`), the
runner for the WASM tests (`.cargo/config.toml`). The checks:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo clippy -p likely-engine --all-targets -- -D warnings               # without `validation`
RUSTFLAGS="-C target-feature=+simd128" cargo clippy -p likely-engine \
    --features validation --all-targets --target wasm32-wasip1 \
    --target-dir target/simd -- -D warnings                              # SIMD128
cargo build --release                                                    # native, `likely`
cargo build --release --target wasm32-unknown-unknown -p likely-wasm     # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo build --release \
    --target wasm32-unknown-unknown -p likely-wasm --target-dir target/simd
cargo test --release -- --include-ignored                                # native
cargo test --release -p likely-engine --test codec                       # without `validation`
cargo test --release -p likely-engine --features validation --target wasm32-wasip1 \
    -- --include-ignored                                                 # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo test --release -p likely-engine \
    --features validation --target wasm32-wasip1 --target-dir target/simd \
    -- --include-ignored                                                 # WASM, SIMD128
```

Natively the kernel tests compare `scalar` with itself; built with SIMD128 they compare the real
SIMD kernels.

The ignored tests (`tests/real.rs`, `tests/tokenizer.rs`) need the dev edition's 135M Q8_0 GGUF:
`python tools/weights.py download` (or `build`) puts it in `.cache/weights/`.
Natively `$LIKELY_GGUF` can point elsewhere; under wasmtime it must be in `.cache/weights/` (the
runner's `--dir` in `.cargo/config.toml` makes the repo readable). Without the GGUF, leave out
`-- --include-ignored`. The real model's golden values change only with the numerics, the coder
or the weights: then update them in `tests/real.rs`, in the same commit.

## Bench page and WASM runner

The spike's WASM build, run outside the browser (Deno) and in browsers (the bench page). Raw
`extern "C"` exports from `likely-wasm`; Phase 3 moves to `wasm-bindgen` and a worker. Both stream
the GGUF into WASM memory and print its SHA-256 (`likely info` prints it natively).

Build both kernels' versions with the two `likely-wasm` lines in *Building and testing*.

Deno (WASM outside a browser; `W` is `.cache/weights/SmolLM2-135M-Q8_0.gguf`):

```sh
deno run --allow-read web/run.js target/simd/wasm32-unknown-unknown/release/likely_wasm.wasm $W fingerprint 4096
deno run --allow-read web/run.js target/simd/wasm32-unknown-unknown/release/likely_wasm.wasm $W bench
deno run --allow-read web/run.js target/simd/wasm32-unknown-unknown/release/likely_wasm.wasm $W prefill 16,1024 1,4,16
```

`prefill DEPTHS BATCHES` times find's batched prefill: 128 tokens after each depth, in batches of
each size. Natively, `likely bench GGUF --depth 16,1024 --steps 128 --batch 1,4,16` does the same.

Browsers: `python engine/web/serve.py`, then <http://127.0.0.1:8766/>. It serves this folder, the
GGUFs from `.cache/weights/` and both WASM builds, cross-origin isolated (COOP/COEP). The page runs
the same fingerprint and bench as `run.js` (not `prefill`) and shows WASM memory.

The fingerprint is greedy from token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits:
the same as `likely fingerprint` natively, so the three must print the same value.
