# The Likely Library: engine

How the Rust engine (`engine/`) works, down to the operation order: the detail that would crowd
[DESIGN.md](DESIGN.md). DESIGN.md says _what_ the engine must guarantee and _why_ (_Coder_,
_Engine_, _Determinism and editions_, _Model and weights_, _Memory_); this file says _how_. The plan
and its status are in [ROADMAP.md](ROADMAP.md).

**Status:** Phase 1 (engine spike) done, except the Firefox check ([ENGINE-SPIKE.md](ENGINE-SPIKE.md)). Its open
choices are settled below. Rejected ideas go in DESIGN.md, except crates checked and not used:
_Our own code, and why_.

## Crates

| Crate           | Kind                     | What                                                                                                                         |
| --------------- | ------------------------ | ---------------------------------------------------------------------------------------------------------------------------- |
| `likely-engine` | `no_std` + `alloc`       | GGUF parsing, kernels, forward pass, KV cache; later coder and tokenizer. No dependencies yet; the coder brings `num-bigint` |
| `likely-cli`    | native binary (`likely`) | `info`, `logits`, `compare`, `ppl`, `bench`, `fingerprint`, `trace`; later `decode`, `encode`. Uses `rayon` and `lexopt`     |
| `likely-wasm`   | `cdylib`                 | The WASM build: raw `extern "C"` exports for now, for the bench page; Phase 3 moves it to `wasm-bindgen` and adds the worker |

Both paths, the Q8_0 `Engine` and the f32 `Reference`, implement one trait, `Forward` (`step`,
`reset`, `cfg`, `name`); `open` picks one for a GGUF, and `fingerprint` and `argmax` work on
either. Threads come from outside through
`Parallel` (the CLI's is rayon), since the engine is `no_std`.

## Our own code, and why

Where a crate could do the job, why we wrote our own, or now don't:

| Ours                            | A crate instead                                   | Why                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------- | ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| GGUF parser (`gguf.rs`)         | `ggus`, `gguf-rs`, `gguf-rs-lib`, candle's reader | Ours is `no_std`, zero-copy over one buffer (the weights live once in WASM memory) and about 370 lines plus tests. Checked in Phase 2 (December 2026): `ggus` 0.5 (MIT, last release June 2025) is zero-copy too, but needs `std` and brings `regex`, `indexmap`, `num_enum` and `ggml-quants`, 4.7k lines; `gguf-rs` 0.1 (MIT) is a CLI as much as a library, with `clap`, `comfy-table`, `serde_json` and a logger as hard dependencies; `gguf-rs-lib` 0.3 (MIT, active) builds `no_std`, but reads through `std::io::Read` into owned buffers and is 13.8k lines with a writer we don't need |
| `exp` (f32)                     | `libm::expf`                                      | The SIMD kernel must do the same operations lane by lane, so the formula has to be ours (_Kernels and operation order_)                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `dexp`, `ln`, `sin_cos` (f64)   | `libm`                                            | Their bits are part of an edition (RoPE angles, the coder), so the algorithm is written down here and can be reimplemented from this file; `libm`'s results are only reproducible by using `libm`                                                                                                                                                                                                                                                                                                                                                                                               |
| `sqrt`                          | `libm::sqrtf`                                     | Same bits either way (correctly rounded is unique); ours saves a dependency for one function. Switch if `libm` comes in for something else                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `round_even`                    | `f32::round_ties_even`                            | `std` only, not `core`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `Fnv`                           | `fnv`                                             | The fingerprint hashes whole 32-bit words, not bytes (_Validation_); five lines                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `Parallel`                      | `rayon` in the engine                             | The engine is `no_std`; rayon is behind `Parallel` in the CLI                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Kernels (matvec, softmax, …)    | BLAS, `gemm`, candle                              | A fixed operation order, ggml's Q8_0 rounding, no FMA, and SIMD equal to scalar bit for bit; libraries choose order and FMA per CPU                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| f16 ↔ f32 (`f16.rs`)            | `half`                                            | Checked: the same bits on every f32, NaN payloads aside (ours always writes the quiet NaN `0x7e00`; finite inputs never make one). But `half` 2.7 always brings `zerocopy` and its proc-macro chain (`syn`, `quote`), built for every engine target, into a crate with no other dependencies; ours is 45 lines with tests. Switch if `half` drops that, or the engine takes on proc macros anyway                                                                                                                                                                                               |
| `.npy` reader (CLI, `files.rs`) | `npyz`                                            | `npyz` brings about 20 crates (`pest`, `num-bigint`, proc macros, a C build script) to read two kinds of array; ours reads exactly those (`<i4`, `<f4`, C order) in about 80 lines, checking every length                                                                                                                                                                                                                                                                                                                                                                                       |
| ~~CLI arguments~~               | `lexopt` (now used)                               | No reason to keep ours; `lexopt` has no dependencies                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |

## Model shape

The engine follows llama.cpp's conventions for these files: tensor names, metadata keys, and
Q/K weights already permuted by its converter for RoPE. The shape is read from the GGUF metadata
(`llama.*` keys), never hard-coded; the engine refuses a file whose
architecture isn't `llama` or whose tensor types it doesn't implement. SmolLM2-135M:

| Key                                                    | Value                             |
| ------------------------------------------------------ | --------------------------------- |
| `block_count`                                          | 30                                |
| `embedding_length`                                     | 576 (18 Q8_0 blocks)              |
| `feed_forward_length`                                  | 1,536                             |
| `attention.head_count` / `head_count_kv`               | 9 / 3 (3 query heads per KV head) |
| `key_length` / `value_length` / `rope.dimension_count` | 64                                |
| `rope.freq_base`                                       | 100,000                           |
| `attention.layer_norm_rms_epsilon`                     | 1e-5 (as f32: 9.999999747e-6)     |
| `vocab_size`                                           | 49,152                            |

Tensors (Q8_0 file: 211 Q8_0, 61 F32): `token_embd.weight` (Q8_0, 576 × 49,152, also the output
layer: there is no `output.weight`), `output_norm.weight` (F32), and per layer `blk.N.`
`attn_norm`, `ffn_norm` (F32), `attn_q` (576 → 576), `attn_k`, `attn_v` (576 → 192),
`attn_output` (576 → 576), `ffn_gate`, `ffn_up` (576 → 1,536), `ffn_down` (1,536 → 576), all Q8_0.
The F32 file has the same tensors, all F32.

## GGUF

- **Our own parser,** zero-copy over one byte buffer: header, metadata, tensor infos, then
  tensors as slices into the buffer at `data_offset + offset` (alignment `general.alignment`,
  default 32). Nothing is copied, so the weights live once in memory. Native reads the file into
  one buffer; WASM gets the buffer written into its memory by JS (later: streamed, Phase 2).
- GGUF v3 only. Tensor types: F32 and Q8_0 (the F32 file is native-only, for the reference path).
- Q8_0 blocks are 34 bytes (fp16 scale `d`, then 32 × i8), so unaligned; read bytewise, and WASM
  loads need no alignment anyway.
- Metadata is 1.8 MB of the file, nearly all the tokenizer (Phase 2).
- **Kept over a crate** (checked in Phase 2: _Our own code, and why_). Streaming load fits it as
  is: the bytes stream into the pre-allocated buffer, then it parses once the buffer is full.

## Forward pass (one token)

Llama, as llama.cpp computes it for these files. `x` is the residual stream (576 × f32); `pos`
is the token's position (token 0, `<|endoftext|>`, at position 0).

1. `x = dequantize(token_embd[token])` (`q × d`, f32).
2. Per layer:
   - `h = rmsnorm(x) ⊙ attn_norm`; `qa = quantize_q8_0(h)`.
   - `q = attn_q · qa`, `k = attn_k · qa`, `v = attn_v · qa` (matvec, below).
   - RoPE on `q` and `k` at `pos`; `k` and `v` appended to the KV cache (quantized).
   - Attention per query head (below); the 9 heads' outputs concatenated, quantized,
     `x += attn_output · quantize_q8_0(o)`.
   - `h = rmsnorm(x) ⊙ ffn_norm`; `qa = quantize_q8_0(h)`;
     `g = ffn_gate · qa`, `u = ffn_up · qa`; `a = silu(g) ⊙ u`;
     `x += ffn_down · quantize_q8_0(a)`.
3. `logits = token_embd · quantize_q8_0(rmsnorm(x) ⊙ output_norm)` (49,152 rows: the largest
   matvec, 28 MB of the 145).

The **f32 reference path** (native only) is the same steps on the F32 GGUF with no quantization
anywhere: plain f32 matvecs and an f32 KV cache.

## Kernels and operation order

Every float operation happens in one fixed order, the same natively and in WASM, scalar or SIMD
(DESIGN.md, _Determinism and editions_). No FMA, no relaxed SIMD, no libm.

- **f16 → f32 and f32 → f16:** our own bit conversions (round to nearest even), since Rust's
  `f16` isn't stable (_Our own code, and why_); the kernels look f16 → f32 up in a 65,536-entry
  table.
- **`quantize_q8_0`** (ggml's `quantize_row_q8_0`), per block of 32: `amax = max |x_j|`;
  `d = amax / 127`; `id = d ≠ 0 ? 1/d : 0`; `q_j = round(x_j × id)`; the block stores
  `f16(d)`. Rounding is **ties to even** (adding and subtracting 1.5 × 2²³, exact for |x| < 2²²), as in
  ggml's x86 SIMD path; ggml's scalar reference uses `roundf` (ties away), so ties can differ from
  llama.cpp's scalar build. `id` comes from the unrounded `d`, as in ggml.
- **Q8_0 dot** (ggml's `vec_dot_q8_0_q8_0`): per block, the integer sum `Σ qx_j × qy_j` (exact in
  i32, so any order); then `sum += sumi as f32 × (dx × dy)`, **blocks in order**, in f32.
- **Matvec:** one Q8_0 dot per output row. SIMD vectorizes **across rows** (each lane a different
  row, each still summing its blocks in order) and within a block's integer sum; threads split
  rows. Results are identical for any lane or thread count. In WASM, four rows at a time, one
  lane per row: `x` widened to i16 once per matvec, each block's integer sum through
  `i32x4.dot_i16x8` (one `pmaddwd` on x86, against ~2× the instructions for `extmul`), the four
  rows' sums transposed into one vector, then the scale step lane-wise. Fast enough
  (ENGINE-SPIKE.md), so no lane-striped block order.
- **RMSNorm** (ggml's): each `x²` in f32, accumulated in f64 in index order,
  `mean = (Σ / n) as f32`, `scale = 1 / sqrt(mean + eps)` in f32; `x × scale`, then `× weight`.
- **`sqrt`:** ours, correctly rounded through an integer square root (`u64::isqrt`), since `core`
  has none; tested against the hardware's on a sweep of all f32s. Only RMSNorm and the attention
  scale use it.
- **RoPE:** llama.cpp's normal mode (adjacent pairs `(2i, 2i+1)`, the converter having permuted
  Q/K): `θ_i = pos × base^(−2i/64)` for i in 0..32, rotate each pair by `θ_i`:
  `(x₀ cos − x₁ sin, x₀ sin + x₁ cos)` in f32. Per token, in f64: `base^(−2i/64)` is
  `dexp(−(2i/64) × ln base)` (the coder's `dexp`; our `ln`: m × 2^e with m in [√½, √2),
  `2·atanh((m−1)/(m+1))` as a series to the 23rd power), then `θ_i = pos × that`, then `sin` and
  `cos` (reduced by π/2 in three parts, fdlibm's constants, then Taylor series to the 17th/18th
  power on |r| ≤ π/4), each rounded to f32. All within 1e-12 of libm's for the angles that occur.
- **Attention,** per query head (head `h` reads KV head `h / 3`): `q` quantized to Q8_0; score
  per cached position `s_t = dot_q8_0(q, k_t) × 0.125` (1/√64, exact); softmax over `t = 0..=pos`:
  `m = max s`, `e_t = exp(s_t − m)`, `S = Σ e_t` in position order, `w_t = e_t / S`; output
  `o = Σ w_t × dequantize(v_t)` in position order, f32. At context 4,096 this is about as much
  work as all the weight matvecs, so it matters for speed. A head's keys are laid out as a Q8_0
  matrix with one row per position, so the scores are one matvec (the same kernel, SIMD across
  positions); the output keeps the head's 64 sums in registers across positions. Heads are
  independent jobs for threads.
- **No KV rotation.** llama.cpp (from the `v1.1.1` we pin) rotates Q, K and V by a 64 × 64
  Hadamard matrix before a quantized KV cache, and the attention output back
  (`LLAMA_ATTN_ROT_DISABLE` turns it off). It buys nothing measurable here (DESIGN.md, _Explored
  and rejected_), so we don't; our reference dumps run llama.cpp with it off.
- **`exp`:** ours, in f32, the coder's `dexp` scheme cut down: 0 below −87 and +∞ above 88
  (so `2^k` is always a normal f32); `k = round_even(x / ln 2)`, `r = (x − k·LN2_HI) − k·LN2_LO`
  (`LN2_HI` with 16 significant bits, so `k·LN2_HI` is exact), Taylor to r⁷ by Horner, times
  `2^k` built from bits; within 2 ulp. SIMD does the same operations lane by lane. One call per
  cached position per head per layer, ~1.1 M per token at 4,096. The coder keeps its f64 `exp`
  (_Coder_).
- **SiLU:** `x / (1 + exp(−x))`.

## KV cache

Q8_0, allocated once for 4,096 positions: per layer, K and V, 3 KV heads × 64 values = 6 Q8_0
blocks (204 bytes) each per position, so 30 × 2 × 204 = 12,240 bytes per token, 50.1 MB in all.
Layout `[layer][K|V][kv head][position][2 blocks]`, so a head's keys are contiguous and
attention streams through them. Written once per token (K after RoPE), then only read. The f32
reference path has its own f32 cache.

## Coder

The POC's algorithm: `dexp`, `quantize` and `fnv` in `poc/coder.js` and `poc/library.js`, which
the port is tested against on synthetic frequency tables. This file and the edition's test
vectors define the coder, not the POC (why each choice, and why the POC isn't binding:
DESIGN.md, _Coder_). The exact interval uses `num-bigint` (`no_std` + `alloc`, MIT/Apache):

- **`exp(x)`, f64, for x ≤ 0:** `0` if x < −50. Otherwise `k = round(x × INV_LN2)` with JS
  `Math.round` semantics (nearest, **ties toward +∞**; Rust's `f64::round` rounds ties away from
  zero, so it differs on negative ties), `INV_LN2 = 1 / 0.6931471805599453`. Then
  `r = (x − k × LN2_HI) − k × LN2_LO` with `LN2_HI = 0.6931471803691238`,
  `LN2_LO = 1.9082149292705877e-10`; Horner over `1/n!` from n = 13 down to 0 (each `1/n!` is
  `1 / (n! as f64)`); times `2^k` from a table built by exact halving. Only `+ − × ÷` and rounding.
- **Logits → frequencies:** logits as f64; `m` = the max; `p_i = exp(l_i − m)`; `S = Σ p_i`
  summed in token-id order; `scale = (2²⁴ − V) / S` computed first; then
  `freq_i = 1 + floor(p_i × scale)`. The total `T = Σ freq_i ≤ 2²⁴`.
- **Exact interval:** `[low, low + range) / 2^K`, starting at `range = 2⁶⁴`, `K = 64`, in
  arbitrary-precision integers. Before each symbol, while `range < 2⁴⁰`, shift both up by 32 bits
  (`K += 32`). Nothing is ever truncated except `r = floor(range / T)`, done identically on both
  sides; sub-intervals in token-id order, each `freq_i × r` wide, the last taking the remainder.
- **Shortest address:** the shortest dyadic `v / 2ⁿ` inside the final interval.
- **Fingerprint:** 32-bit FNV-1a (offset basis `0x811c9dc5`, prime `0x01000193`), XORing in each
  whole 32-bit frequency (not bytes), over every frequency table used, in order.

## Validation

Keeping the engine correct and deterministic from Phase 2 to the freeze and after. "Correct"
means close to llama.cpp on the same GGUF (an independent implementation on identical weights);
"deterministic" means bit-identical everywhere, which is what an edition needs. The spike's
go/no-go criteria and results are in [ENGINE-SPIKE.md](ENGINE-SPIKE.md).

### Tools

- **llama.cpp reference dumps:** `tools/reference.py` (the pinned build's `llama.dll` through
  ctypes, as `measure.py` does) tokenizes each corpus slice as llama-perplexity does, and writes
  llama.cpp's logits for the first 512 tokens, one token at a time from token 0, into
  `.cache/reference/`: the Q8_0 GGUF with a Q8_0 KV cache and flash attention, its KV rotation
  off (_No KV rotation_), and the F32 GGUF with f32 everywhere. Until the tokenizer exists
  (Phase 2), these ids are also the engine's input. The files, all `.npy` (`numpy.save`; read by
  the CLI's `files.rs`):
  - `<slice>.tokens.npy`: the slice's token ids, int32, `[count]`. Whether a chunk starts with
    BOS comes from the GGUF (`tokenizer.ggml.add_bos_token`), as in llama-perplexity.
  - `<GGUF tag>.<slice>.n<N>[.rot].inputs.npy`: the n input ids, int32, `[n]`: token 0, then the
    slice's first n − 1 tokens.
  - `<GGUF tag>.<slice>.n<N>[.rot].logits.npy`: llama.cpp's logits, float32, `[n, vocab]`, row i
    the logits after input i.
- **Trace:** `reference.py trace` runs token 0 through both engines and compares every
  intermediate tensor, from llama.cpp's eval callback and `likely trace` (the engine's
  `step_traced`, which hands each tensor to a closure under llama.cpp's name, `attn_norm-0` …
  `l_out-29`).
- **`likely logits`** runs the same ids and compares per position: max |Δlogit|, KL divergence,
  top-1 and top-5 agreement.
- **`likely ppl`** does what `llama-perplexity` does (chunks of 4,096 tokens, the first token
  replaced by BOS only if the vocabulary asks for it, which SmolLM2's doesn't; the second half of
  each chunk scored) on the same tokens, so it compares with `measure.py`'s
  numbers chunk for chunk.
- **Logit fingerprint:** 32-bit FNV-1a over the bit patterns of every logit at every step: the
  forward pass alone. The coder's fingerprint (_Coder_) adds the frequency tables on top from
  Phase 2.
- **`likely bench`** and the bench page: fill the KV cache to depth `n`, then time 20
  single-token steps; `n` = 16, 1,024, 4,076 (so the timed steps end at 4,096).

### Correctness from Phase 2 on

Fast tests run on every change with no download; the rest need the real GGUF (cached in CI).

- **Kernels, without a model** (done): f16 ↔ f32 over all 65,536 f16 values and the f32 edge
  cases; `quantize_q8_0` on ties, zeros and extremes; each SIMD kernel against its `scalar`
  version on random inputs and edge cases, bit for bit (_Building and testing_); `exp`, `sin`,
  `cos` against the f64 values to a stated error; `dexp` against golden values from `coder.js`.
- **CLI, without a model** (done): `info`, `compare`, usage, and bad or truncated files (an
  error, never a panic). The commands that run a model wait for the tiny test model.
- **Coder, without a model:** vectors from `coder.js` on synthetic frequency tables (intervals,
  decoded symbols, shortest addresses, fingerprints), the coder's `exp` bit for bit against
  `dexp`.
- **Tiny test model** (2 layers, small vocab, random weights from a fixed seed, a few KB in the
  repo): forward pass and KV cache in milliseconds, against golden logits from llama.cpp run on
  the same file once, and its logit fingerprint.
- **Tokenizer:** vectors against HF `tokenizers` (Unicode, CJK, emoji, code, whitespace runs);
  detokenizing gives back the input bytes.
- **Real model:** the spike's criteria 1–3 (ENGINE-SPIKE.md) stay as regression tests (on fewer tokens); golden
  logit and coder fingerprints at 256 / 1,024 / 4,096 tokens for fixed addresses; round trips
  (empty, Unicode, gibberish, cap-length): encode, decode, same text, and the shortest
  address decodes to it.
- **Everywhere the same:** the golden fingerprints natively, in Node and, from Phase 3, in
  headless Chrome and Firefox in CI (Safari by hand); 1 and N threads.
- **After the freeze:** a change to the engine must reproduce every `v1` golden fingerprint, or
  it is a new edition. The published vectors and the native CLI let anyone check an address
  offline.

## WASM build

- `wasm32-unknown-unknown` with `-C target-feature=+simd128`; kernels use `core::arch::wasm32`
  SIMD128 intrinsics behind `cfg(target_feature = "simd128")`, with a scalar path in the same
  order (tests check both agree).
- **Threads** need `+atomics,+bulk-memory` and a `core`/`alloc` rebuilt with them, which on our
  pinned stable toolchain means `-Zbuild-std` (nightly or `RUSTC_BOOTSTRAP`). **WASM stays one
  thread:** one thread meets the speed criterion, so no unstable build for an edition; threads
  remain a native-only option (the CLI's `--threads`), checked to give the same bits.
- **Runs in:** a WASM runtime outside the browser (Deno or Node in the spike, Node in CI from
  Phase 3), and Chrome and Firefox through the bench page `engine/web/`, served with COOP/COEP
  (as `poc/serve.py` does) with the GGUF from `.cache/weights/`.

## Building and testing

From `engine/`. Development tools, pinned: the Rust toolchain in `rust-toolchain.toml` (rustup
installs it with its targets), and **wasmtime** at the version CI pins (`WASMTIME_VERSION` in
`.github/workflows/engine.yml`; `cargo install wasmtime-cli --locked --version <that>`), the
runner for the WASM tests (`.cargo/config.toml`). CI (`.github/workflows/engine.yml`) runs all of
the following on every pull request that changes `engine/` or the workflow; its `engine` job, the
one for branch protection to require, passes on pull requests that change neither:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo build --release                                                    # native, `likely`
cargo build --release --target wasm32-unknown-unknown -p likely-wasm     # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo build --release \
    --target wasm32-unknown-unknown -p likely-wasm --target-dir target/simd
cargo test --release                                                     # native
cargo test --release -p likely-engine --target wasm32-wasip1             # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo test --release -p likely-engine \
    --target wasm32-wasip1 --target-dir target/simd                       # WASM, SIMD128
```

Natively the kernel tests compare `scalar` with itself; built with SIMD128 they compare the real
SIMD kernels.
