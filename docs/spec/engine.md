# The engine

How the Rust engine (`engine/`) computes, down to the operation order: crates, forward pass,
kernels, KV cache, memory and the WASM build. The API and the worker:
[engine-api.md](engine-api.md). Build and test commands: `engine/README.md`.

## Crates

Our own forward pass in Rust, compiled natively and to WASM; quantization, coder and tokenizer are
in the same crate. Why ours: [0019](../decisions/0019-own-rust-engine.md); which code is ours and
which crates: [0025](../decisions/0025-own-code-vs-crates.md).

| Crate | Kind | What |
|---|---|---|
| `likely-engine` | `no_std` + `alloc` | GGUF parsing, kernels, forward pass, KV cache, tokenizer, coder, the API. Two dependencies: `num-bigint` (with `num-integer` and `num-traits`), for the coder, and `sha2`, for the [streaming load](model.md#gguf); in WASM a third, `bytemuck`, for the SIMD128 kernels' loads and stores ([WASM build](#wasm-build)). Feature `validation`: the raw forward pass and the tools' hooks, which it only makes available ([0039](../decisions/0039-validation-crate.md)) |
| `likely-engine-validation` | `std` library | What checks the engine against llama.cpp: the reference files' readers, the logit comparison, bits per token, token 0's traces ([validation.md#tools](validation.md#tools)); and the tests that need them, with the logit fingerprints |
| `likely-cli` | native binary (`likely`) | `info`, `logits`, `compare`, `ppl`, `bench`, `fingerprint`, `trace`, `decode`, `encode`; `logits`, `compare`, `ppl` and `trace` on `likely-engine-validation`. Uses `lexopt` |
| `likely-wasm` | `cdylib` | The WASM build: raw `extern "C"` exports for the bench page and the Deno runner (one-token steps, the fingerprint, a batched prefill). Status: planned (Phase 3): `wasm-bindgen` and the worker |

Source layout (`likely-engine/src`), one file per struct or trait:

- `model.rs`: the `Model` trait and `open`; `model/`: `state.rs` (the `State` trait), `config.rs`,
  `weights.rs` (the layout and helpers both paths share), and each path as `q8_model.rs` /
  `q8_state.rs` and `f32_model.rs` / `f32_state.rs`.
- `codec.rs`: the document rules and their small types; `codec/`: `decoder.rs`, `encoder.rs`.
- `error.rs`, `coder.rs` ([coder.md](coder.md)), `tokenizer.rs` (+ `tokenizer/`;
  [model.md#tokenizer](model.md#tokenizer)), `gguf.rs` ([model.md#gguf](model.md#gguf)),
  `kernels.rs`, `math.rs`, `f16.rs`.

The engine is `no_std` and runs on one thread, natively as in WASM. The engine and the CLI are
`#![forbid(unsafe_code)]`. Why: [0025](../decisions/0025-own-code-vs-crates.md),
[0035](../decisions/0035-no-unsafe-engine.md), [0037](../decisions/0037-one-thread.md). Rust is pinned in `engine/rust-toolchain.toml`,
part of the engine commit an edition pins ([editions.md#what-an-edition-is](editions.md#what-an-edition-is)).

## Forward pass

Llama, as llama.cpp computes it for these files ([model.md](model.md)). `x` is the residual stream
(576 × f32); `pos` is the token's position (token 0, `<|endoftext|>`, at position 0).

1. `x = dequantize(token_embd[token])` (`q × d`, f32).
2. Per layer:
   - `h = rmsnorm(x) ⊙ attn_norm`; `qa = quantize_q8_0(h)`.
   - `q = attn_q · qa`, `k = attn_k · qa`, `v = attn_v · qa` (matvec, below).
   - RoPE on `q` and `k` at `pos`; `k` and `v` appended to the KV cache (quantized).
   - Attention per query head (below); the 9 heads' outputs concatenated, quantized,
     `x += attn_output · quantize_q8_0(o)`.
   - `h = rmsnorm(x) ⊙ ffn_norm`; `qa = quantize_q8_0(h)`; `g = ffn_gate · qa`,
     `u = ffn_up · qa`; `a = silu(g) ⊙ u`; `x += ffn_down · quantize_q8_0(a)`.
3. `logits = token_embd · quantize_q8_0(rmsnorm(x) ⊙ output_norm)` (49,152 rows: the largest
   matvec, 28 MB of the 145).

The **F32 path** (native only, for validation) is the same steps on the F32 GGUF with no
quantization anywhere: plain f32 matvecs and an f32 KV cache.

**Batched prefill** (find; the rules in [editions.md#determinism-rules](editions.md#determinism-rules)):
the Q8_0 path runs up to a batch of tokens per call, one row per token in every buffer, and a
one-token step is a batch of one. Every row-wise step above (embedding, RMSNorm, quantization,
RoPE at each token's position, SwiGLU, residual adds) runs per token. Matrix multiplies take the
batch's rows together: the rows go in tiles of 32 KB of weights, and every token of the
batch runs the matvec kernel over a tile before the next, so each value is the one-token matvec's.
Attention stores the whole batch's K and V first; then each head runs the
batch's tokens in turn, token i over positions 0..=pos + i, with the one-token kernels. The encoder runs 16 tokens per batch
(`Encoder::BATCH`); the decoder, one. The F32 path takes a batch one token at a time.

## Kernels and operation order

Every float operation happens in one fixed order, the same natively and in WASM, scalar or SIMD
([editions.md](editions.md)). No FMA, no relaxed SIMD, no libm.

- **f16 → f32 and f32 → f16:** our own bit conversions (round to nearest even); the kernels look
  f16 → f32 up in a 65,536-entry table, `f16::TABLE`, a `static [f32; 65536]` built at compile
  time ([0038](../decisions/0038-f16-table-static.md)).
- **`quantize_q8_0`** (ggml's `quantize_row_q8_0`), per block of 32: `amax = max |x_j|`;
  `d = amax / 127`; `id = d ≠ 0 ? 1/d : 0`; `q_j = round(x_j × id)`; the block stores `f16(d)`.
  Rounding is **ties to even** (adding and subtracting 1.5 × 2²³, exact for |x| < 2²²), as in
  ggml's x86 SIMD path; ggml's scalar reference uses `roundf` (ties away), so ties can differ from
  llama.cpp's scalar build. `id` comes from the unrounded `d`, as in ggml.
- **Q8_0 dot** (ggml's `vec_dot_q8_0_q8_0`): per block, the integer sum `Σ qx_j × qy_j` (exact in
  i32, so any order); then `sum += sumi as f32 × (dx × dy)`, **blocks in order**, in f32.
- **Matvec:** one Q8_0 dot per output row. SIMD vectorizes **across rows** (each lane a different
  row, each still summing its blocks in order) and within a block's integer sum. Results are
  identical for any lane count. In WASM, four rows at a time, one lane
  per row: `x` widened to i16 once per matvec, each block's integer sum through
  `i32x4.dot_i16x8`, the four rows' sums transposed into one vector, then the scale step lane-wise.
- **RMSNorm** (ggml's): each `x²` in f32, accumulated in f64 in index order,
  `mean = (Σ / n) as f32`, `scale = 1 / sqrt(mean + eps)` in f32; `x × scale`, then `× weight`.
- **`sqrt`:** ours, correctly rounded through an integer square root (`u64::isqrt`)
  ([0025](../decisions/0025-own-code-vs-crates.md)); tested against the hardware's on a sweep of all f32s. Only RMSNorm and the attention
  scale use it.
- **RoPE:** llama.cpp's normal mode (adjacent pairs `(2i, 2i+1)`, the converter having permuted
  Q/K): `θ_i = pos × base^(−2i/64)` for i in 0..32, rotate each pair by `θ_i`:
  `(x₀ cos − x₁ sin, x₀ sin + x₁ cos)` in f32. Per token, in f64: `base^(−2i/64)` is
  `dexp(−(2i/64) × ln base)` (the coder's `dexp`; our `ln`: m × 2^e with m in [√½, √2),
  `2·atanh((m−1)/(m+1))` as a series to the 23rd power), then `θ_i = pos × that`, then `sin` and
  `cos` (reduced by π/2 in three parts, fdlibm's constants, then Taylor series to the 17th/18th
  power on |r| ≤ π/4), each rounded to f32. All within 1e-12 of libm's for the angles that occur.
- **Attention,** per query head (head `h` reads KV head `h / 3`): `q` quantized to Q8_0; score per
  cached position `s_t = dot_q8_0(q, k_t) × 0.125` (1/√64, exact); softmax over `t = 0..=pos`:
  `m = max s`, `e_t = exp(s_t − m)`, `S = Σ e_t` in position order, `w_t = e_t / S`; output
  `o = Σ w_t × dequantize(v_t)` in position order, f32. At context 4,096 this is about as much work
  as all the weight matvecs. A head's keys are laid out as a Q8_0 matrix with one row per position,
  so the scores are one matvec (the same kernel, SIMD across positions); the output keeps the
  head's 64 sums in registers across positions. Heads run one after another, each over one
  head's scores (`max_ctx` floats of scratch).
- **No KV rotation** (llama.cpp's Hadamard rotation before a quantized KV cache); reference dumps
  run llama.cpp with it off. Why: [0016](../decisions/0016-ggml-quantization-no-kv-rotation.md).
- **`exp`:** ours, in f32, the coder's `dexp` scheme cut down: 0 below −87 and +∞ above 88 (so
  `2^k` is always a normal f32); `k = round_even(x / ln 2)`, `r = (x − k·LN2_HI) − k·LN2_LO`
  (`LN2_HI` with 16 significant bits, so `k·LN2_HI` is exact), Taylor to r⁷ by Horner, times `2^k`
  built from bits; within 2 ulp. SIMD does the same operations lane by lane. One call per cached
  position per head per layer, ~1.1 M per token at 4,096. The coder keeps its f64 `exp`.
- **SiLU:** `x / (1 + exp(−x))`.

## KV cache

Q8_0, allocated once for the slot's cap: per layer, K and V, 3 KV heads × 64 values = 6 Q8_0
blocks (204 bytes) each per position, so 30 × 2 × 204 = 12,240 bytes per token, 50.1 MB at 4,096.
Layout `[layer][K|V][kv head][position][2 blocks]`, so a head's keys are contiguous and attention
streams through them. Written once per token (K after RoPE), then only read, in place. The F32
path has its own f32 cache. Why: [0021](../decisions/0021-kv-cache-in-place.md).

### Rolling KV cache

Status: planned (Phase 10). Why: [0032](../decisions/0032-rolling-context.md).

- **One attention sink plus a window** (StreamingLLM style): keep the first token (token 0 at
  position 0) plus the last W tokens, W + 1 entries in all, and evict the oldest window entry each
  step with no recomputation. Cost per token stays at the cost at context W. A document is
  unchanged until its context passes W + 1 entries.
- **W = 4,096,** set by memory ([#memory](#memory)).
- **RoPE:** window keys keep their absolute positions (rotated once). Sink keys are stored
  unrotated and rotated each step as if just before the window, so their distance never exceeds
  W. `sin`/`cos` are our own (f64, fixed range reduction), computed per position, with no table.
- **Editions:** W and the sink rule are part of the edition.

## Memory

Status: planned (Phase 3). Why: [0026](../decisions/0026-memory-budget.md).

- **Budget: 200 MB peak:** weights, one KV slot and scratch together. 135M Q8_0 takes
  144.8 + 50.1 = 194.9 MB before scratch, so scratch gets ~5 MB. A one-token step needs well under
  1 MB (logits are 49,152 × 4 bytes = 0.2 MB). An encoder's batch of 16 takes 3.67 MB of scratch
  (229 KB per token, 0.2 MB of it logits): measurements in
  [records/batched-prefill.md](../records/batched-prefill.md).
- **Allocated once at load:** weights plus one KV slot. A device that can't afford it fails on the
  boot screen, not mid-document.
- **One KV slot:** only the current document keeps decoder state; opening another document reuses
  its decoder. A find running while a document stays open needs a second slot, about 245 MB in
  all: decided with the app (Phase 4).
- **Loading:** the GGUF is streamed straight into the pre-allocated WASM memory and hashed there
  (streaming SHA-256), so it's never held twice.

## WASM build

- `wasm32-unknown-unknown` with `-C target-feature=+simd128`; kernels use `core::arch::wasm32`
  SIMD128 intrinsics behind `cfg(target_feature = "simd128")`, loading and storing through
  `bytemuck`, with a scalar path in the same order (tests check both agree).
- **One thread,** as natively. Why: [0037](../decisions/0037-one-thread.md).
- **Runs in:** a WASM runtime outside the browser (wasmtime in tests, Deno for the bench), and
  Chrome and Firefox through the bench page `engine/web/`, served with COOP/COEP.
