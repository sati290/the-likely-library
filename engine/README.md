# Engine

The Rust engine: how to build and test it, and the bench page. How it works:
[docs/spec/engine.md](../docs/spec/engine.md).

## Building and testing

From `engine/`. Development tools, pinned: the Rust toolchain in `rust-toolchain.toml` (rustup
installs it with its targets), and **wasmtime** at the version CI pins (`WASMTIME_VERSION` in
`.github/workflows/engine.yml`; `cargo install wasmtime-cli --locked --version <that>`), the
runner for the WASM tests (`.cargo/config.toml`). CI (`.github/workflows/engine.yml`) runs all of
the following on pull requests that change `engine/`, `editions/`, `tools/weights.py` or the
workflow, nightly on main (23:00 UTC), and by hand. A run is skipped when those paths' exact
content already passed (a marker cache keyed on their git tree ids), so a push of docs only, or a
night with nothing new, costs seconds; once a marker expires (7 days unused), the next nightly run
tests again, and refreshes main's caches on the way. Its `engine` job, the one for branch
protection to require, passes when nothing ran:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo clippy -p likely-engine --all-targets -- -D warnings               # without `validation`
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
`python tools/weights.py download` (or `build`) puts it in `.cache/weights/`, where CI caches it.
Natively `$LIKELY_GGUF` can point elsewhere; under wasmtime it must be in `.cache/weights/` (the
runner's `--dir` in `.cargo/config.toml` makes the repo readable). Without the GGUF, leave out
`-- --include-ignored`. The real model's golden values change only with the numerics, the coder
or the weights: then update them in `tests/real.rs`, in the same commit.

## Bench page and WASM runner

The spike's WASM build, run outside the browser (Deno) and in browsers (the bench page). Raw
`extern "C"` exports from `likely-wasm`; Phase 3 moves to `wasm-bindgen` and a worker.

Build both kernels' versions with the two `likely-wasm` lines in *Building and testing*.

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
