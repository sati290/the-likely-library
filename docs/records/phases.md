# Finished phases

The checklists of finished roadmap phases, moved here from [ROADMAP.md](../ROADMAP.md) as they
finish. Section references in them are to the docs as they were then.

## 0. Decisions and setup ✅

- [x] **License files**: `LICENSE-MIT` and `LICENSE-APACHE` at the root (dual MIT OR
  Apache-2.0, the Rust convention). `THIRD_PARTY_NOTICES` credits SmolLM2 (Apache-2.0), ggml
  (MIT, needed if engine code is ported from it), the fonts (OFL 1.1, bundled unmodified; check
  the Reserved Font Name before subsetting) and the crates (generated with `cargo about` once
  there are any). No GPL dependencies; check the GGUF loader crate's license when picking it.
- [x] **Repo layout**: `poc/`, `docs/` and `engine/` done. `app/`
  waits for Phase 4: the first phases are engine-only.
- [x] **Engine toolchain**: a Cargo workspace in `engine/` with one crate, `likely-engine`
  (`no_std`); Rust pinned in `engine/rust-toolchain.toml` with the `wasm32-unknown-unknown`
  target. `wasm-bindgen` joins in Phase 3.
- [x] **Weights source** ([0015](../decisions/0015-gguf-built-by-us.md)): all the candidates (135M and
  360M, Q8_0, Q5_0 and Q4_0) made by us from HuggingFaceTB's base safetensors at pinned commits, with
  llama.cpp `v1.1.1`: f32 GGUF, then `llama-quantize` with the tied embedding pinned to Q8_0.
  Rebuilds give the same SHA-256. The published GGUFs were rejected as sources
  ([0015](../decisions/0015-gguf-built-by-us.md)).

- [x] **Edition record and fetch script**: `editions/dev.toml` and `tools/weights.py`
  (`tools/README.md`): `build [--edition E] [NAME…]` lazily sets up llama.cpp, the locked tools
  venv (`tools/uv.lock`) and llama.cpp's tools, fetches the sources and builds the GGUFs, into the git-ignored `.cache/`. Until the R2 upload (Phase 2) the sources come from Hugging Face; from then on, the GGUF
  also lives in public R2 and the source safetensors in a private R2 archive.

## 0.5. Model and quantization choice (llama.cpp's tools) ✅

Decide the model and GGUF *before* the engine, so the engine implements only the ggml types that
GGUF uses (plus an F32 path, native only). Each edition is pinned to its own engine
build, which implements only its own edition's ggml types (a Q5_0 or Q4_0 edition still needs
Q8_0 for the embedding and the activations).

- [x] **How: llama.cpp's own tools on the candidate GGUFs**, no simulation of our own. Our engine
  adopts ggml's whole quantization scheme (weights, activations, KV), so llama.cpp measures what
  the engine will do, up to float summation order.
- [x] **Measurements** (`tools/measure.py`, results and reading in
  [model-choice.md](model-choice.md)):
  - **Bits per token on a varied text corpus** (wiki, fiction, code): `llama-perplexity` at
    context 4,096, bits/token = log₂(perplexity). Not just a quality proxy: it *is* the library's
    measure, the average address length per token. Again at context 512, for first pages, and
    for 135M Q8_0 from 1,024 to the trained 8,192 (360M Q5_0 at 2,048).
  - **KV cache:** Q8_0 vs f16, both with flash attention: Q8_0 costs at most +0.002 bits/token.
  - **Random samples at temperature 1** from token 0, read by eye, and whole random documents to
    the cap (sampled through llama.cpp's C API: `llama-completion` can't start at token 0).
  - Peak memory: GGUF size + one KV slot at 4,096.
  - **K-quants** checked and dropped: Q4_K_M ends up mostly Q5_0 ([0014](../decisions/0014-smollm2-135m-q8-0.md)).
- [x] **Candidates:** 135M and 360M, each Q8_0, Q5_0 and Q4_0 (Q5_0 added once Q4_0 measured that
  costly), our own files (`editions/dev.toml`), the tied embedding Q8_0 in all of them. The
  numbers: [model-choice.md](model-choice.md).
- [x] **Pick** (2026-12-05): **135M Q8_0 at context 4,096**, chosen for size (145 MB download,
  ~195 MB peak) over 360M's 10% fewer bits per token. Memory budget set at **200 MB peak**,
  scratch included ([0026](../decisions/0026-memory-budget.md)). The reasons and the rejected options are in
  [0014](../decisions/0014-smollm2-135m-q8-0.md). `editions/dev.toml` still lists every candidate, so the
  measurements can be rerun.
**Speed** isn't part of this choice: it needs the real engine, and the spike measures it (its
go/no-go is about the engine, at the model chosen here).

## 1. Engine spike (go/no-go) ✅

A `runq.c`-style forward pass for SmolLM2-135M Q8_0 in Rust, checked against llama.cpp and timed in
browsers. The engine details (crates, kernels, operation order, KV layout) and the tools are in
[spec/engine.md](../spec/engine.md); the go/no-go criteria, results and decision in [engine-spike.md](engine-spike.md). Parser,
kernels and forward pass, the native CLI and the WASM crate are the start of the real engine, which
later phases extend. Tokenizer and coder wait for Phase 2: the spike feeds token ids tokenized by
llama.cpp.

1. [x] **Scaffold:** `likely-cli` (native binary `likely`) and `likely-wasm` (raw
   `extern "C"` exports for now; `wasm-bindgen` joins in Phase 3) in the workspace;
   `likely-engine` gets `alloc`.
2. [x] **GGUF parser,** zero-copy, F32 and Q8_0; `likely info` lists metadata and tensors, checked
   against gguf-py's dump of both 135M files (same tensors, types, shapes, offsets and keys).
3. [x] **Validation tools:** the llama.cpp reference dumps (`tools/reference.py`), `likely logits`
   and `likely ppl`; also `likely compare`, `likely trace` and `reference.py trace`.
4. [x] **f32 reference path** (native only, F32 GGUF, scalar, f32 KV), meeting criterion 1: proves
   the architecture (RoPE mode, GQA mapping, norms) before quantization enters.
5. [x] **Q8_0 path:** activation quantization, Q8_0 matvec, Q8_0 KV cache appended in place, in
   [spec/engine.md](../spec/engine.md#kernels-and-operation-order)'s operation order, meeting criterion 2.
6. [x] **Bits per token** on the corpus, meeting criterion 3.
7. [x] **WASM:** SIMD128 kernels (a scalar path in the same order) and the bench page
   `engine/web/`, meeting criterion 4 except for Firefox, which wasn't available: still to check.
8. [x] **Speed and memory** (criteria 5 and 6): native 1 and 4 threads, WASM 1 thread (it stays one: 4 if
   `-Zbuild-std` threads work, [0020](../decisions/0020-wasm-single-thread.md)), against the POC baseline
   ([poc.md](poc.md#baseline-measurements)).
9. [x] **Decide** go/no-go: results and the decision in [engine-spike.md](engine-spike.md), and the
   spike's open choices (`exp` precision, RoPE angles, block order, WASM threads) settled.

**Go** when [engine-spike.md](engine-spike.md)'s six criteria hold. **No-go** falls back to llama.cpp/ggml in
WASM ([0019](../decisions/0019-own-rust-engine.md)). **Decided: go** (2026-12-05; [engine-spike.md](engine-spike.md)). Left over: the
Firefox fingerprint (criterion 4), at the latest with Phase 3's cross-browser CI.
