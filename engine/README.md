# Engine

The Rust engine: how to build and test it, and the bench page. How it works: the code's doc
comments, and [docs/architecture.md](../docs/architecture.md) for the big picture.

## Building and testing

From `engine/`. Development tools, pinned: the Rust toolchain in `rust-toolchain.toml` (rustup
installs it with its targets), and **wasmtime** at the version CI pins (`WASMTIME_VERSION` in
`.github/workflows/engine.yml`; `cargo install wasmtime-cli --locked --version <that>`), the
runner for the WASM tests (`.cargo/config.toml`). The checks:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo clippy -p likely-engine --all-targets -- -D warnings               # without `validation`
cargo clippy -p likely-engine-validation --test reference -- -D warnings # `test = false`
RUSTFLAGS="-C target-feature=+simd128" cargo clippy -p likely-engine \
    -p likely-engine-validation --features likely-engine/validation \
    --all-targets --target wasm32-wasip1 --target-dir target/simd \
    -- -D warnings                                                       # SIMD128
cargo clippy -p likely-wasm --target wasm32-unknown-unknown \
    -- -D warnings                                                       # the app's WASM
cargo clippy -p likely-wasm --features raw \
    --target wasm32-unknown-unknown -- -D warnings                       # the bench page's
cargo build --release                                                    # native, `likely`
cargo build --release --target wasm32-unknown-unknown -p likely-wasm     # WASM, SIMD128
cargo test --release -- --include-ignored                                # native
cargo test --release -p likely-engine --test codec                       # without `validation`
cargo test --release -p likely-engine -p likely-engine-validation \
    --features likely-engine/validation --target wasm32-wasip1 \
    -- --include-ignored                                                 # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo test --release -p likely-engine \
    -p likely-engine-validation --features likely-engine/validation \
    --target wasm32-wasip1 --target-dir target/simd -- --include-ignored  # WASM, SIMD128
```

CI runs the same, with `--skip logit_fingerprint_4096` after `--include-ignored`: the whole cap
takes about 90 s natively and minutes under wasmtime, so it runs locally only.

Natively the kernel tests compare `scalar` with itself; built with SIMD128 they compare the real
SIMD kernels.

The ignored tests (`likely-engine`'s `tests/real.rs` and `tests/tokenizer.rs`,
`likely-engine-validation`'s `tests/fingerprints.rs`) need the dev edition's 135M Q8_0 GGUF:
`python tools/weights.py download` (or `build`) puts it in `.cache/weights/`.
Natively `$LIKELY_GGUF` can point elsewhere; under wasmtime it must be in `.cache/weights/` (the
runner's `--dir` in `.cargo/config.toml` makes the repo readable). Without the GGUF, leave out
`-- --include-ignored`. The real model's golden values change only with the numerics, the coder
or the weights: then update them in `tests/real.rs` and `tests/fingerprints.rs`, in the same
commit.

### Against llama.cpp (local only)

`likely-engine-validation`'s `reference` tests check the engine against llama.cpp: the spike's
criteria ([research/engine-spike.md](../docs/research/engine-spike.md#criteria)). Not in a plain
`cargo test` (`test = false`), since they need files only made locally, from the repo's root:
`python tools/weights.py build` (the F32 GGUF), then `python tools/reference.py tokens`, `logits`
and `trace` (the last runs `likely trace`, so build the CLI first). About 4 minutes:

```sh
cargo test --release -p likely-engine-validation --test reference
```

`$LIKELY_REFERENCE` and `$LIKELY_GGUF_F32` can point elsewhere than `.cache/reference/` and
`.cache/weights/SmolLM2-135M-F32.gguf`.

## Bench page and WASM runner

The spike's WASM build, run outside the browser (Deno) and in browsers (the bench page). Raw
`extern "C"` exports from `likely-wasm`'s `raw` feature, in place of the wasm-bindgen API that
`tools/engine.py` builds for the app; Phase 3 deletes them. Both stream
the GGUF into WASM memory and print its SHA-256 (`likely info` prints it natively).

Build it into its own target directory, so the default build (the app's) doesn't overwrite it:
`cargo build --release --target wasm32-unknown-unknown -p likely-wasm --features raw --target-dir target/raw`.

Deno (WASM outside a browser; `W` is `.cache/weights/SmolLM2-135M-Q8_0.gguf`):

```sh
deno run --allow-read web/run.js target/raw/wasm32-unknown-unknown/release/likely_wasm.wasm $W fingerprint 4096
deno run --allow-read web/run.js target/raw/wasm32-unknown-unknown/release/likely_wasm.wasm $W bench
deno run --allow-read web/run.js target/raw/wasm32-unknown-unknown/release/likely_wasm.wasm $W prefill 16,1024 1,4,16
```

`prefill DEPTHS BATCHES` times find's batched prefill: 128 tokens after each depth, in batches of
each size. Natively, `likely bench GGUF --depth 16,1024 --steps 128 --batch 1,4,16` does the same.

Browsers: `python engine/web/serve.py`, then <http://127.0.0.1:8766/>. It serves this folder, the
GGUFs from `.cache/weights/` and the WASM build, cross-origin isolated (COOP/COEP). The page runs
the same fingerprint and bench as `run.js` (not `prefill`) and shows WASM memory.

The fingerprint is greedy from token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits:
the same as `likely fingerprint` natively, so the three must print the same value.
