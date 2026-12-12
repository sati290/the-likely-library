# Engine

The Rust engine: how to build and test it. How it works: the code's doc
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

The ignored tests need the dev edition's 135M Q8_0 GGUF: `python tools/weights.py download` puts
it in `.cache/weights/` (natively, `$LIKELY_GGUF` can point elsewhere). Without it, leave out
`-- --include-ignored`. When the numerics, the coder or the weights change, update the real
model's golden values in `tests/real.rs` and `tests/fingerprints.rs` in the same commit.

### Against llama.cpp (local only)

`likely-engine-validation`'s `reference` tests check the engine against llama.cpp: the spike's
criteria ([research/engine-spike.md](../docs/research/engine-spike.md#criteria)). Not in a plain
`cargo test` (`test = false`). First, from the repo's root: `python tools/weights.py build`, then
`python tools/reference.py tokens`, `logits` and `trace` (after building the CLI). About 4 minutes:

```sh
cargo test --release -p likely-engine-validation --test reference
```

`$LIKELY_REFERENCE` and `$LIKELY_GGUF_F32` can point elsewhere than `.cache/reference/` and
`.cache/weights/SmolLM2-135M-F32.gguf`.
