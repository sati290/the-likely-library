# Bench page and WASM runner (Phase 1)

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
