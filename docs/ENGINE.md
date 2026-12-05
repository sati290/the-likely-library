# The Likely Library: engine

How the Rust engine (`engine/`) works, down to the operation order: the detail that would crowd
[DESIGN.md](DESIGN.md). DESIGN.md says *what* the engine must guarantee and *why* (*Engine*,
*Determinism and editions*, *Model and weights*, *Memory*); this file says *how*. The plan and
its status are in [ROADMAP.md](ROADMAP.md).

**Status:** Phase 1 (engine foundation). Items marked *(Phase 1)* are still to be settled by it;
the rest is decided. Rejected ideas go in DESIGN.md, not here.

## Crates

| Crate | Kind | What |
|---|---|---|
| `likely-engine` | `no_std` + `alloc` | GGUF parsing, kernels, forward pass, KV cache; later coder and tokenizer |
| `likely-cli` | native binary (`likely`) | `info`, `logits`, `ppl`, `bench`; later `decode`, `encode`, `fingerprint` |
| `likely-wasm` | `cdylib` | The WASM build: raw `extern "C"` exports for now, for the bench page; Phase 3 moves it to `wasm-bindgen` and adds the worker |

Phase 1 builds the foundation the later phases extend, not a prototype: if it says go, Phase 2
carries on from this code.

## Model shape

Read from the GGUF metadata (`llama.*` keys), never hard-coded; the engine refuses a file whose
architecture isn't `llama` or whose tensor types it doesn't implement. SmolLM2-135M:

| Key | Value |
|---|---|
| `block_count` | 30 |
| `embedding_length` | 576 (18 Q8_0 blocks) |
| `feed_forward_length` | 1,536 |
| `attention.head_count` / `head_count_kv` | 9 / 3 (3 query heads per KV head) |
| `key_length` / `value_length` / `rope.dimension_count` | 64 |
| `rope.freq_base` | 100,000 |
| `attention.layer_norm_rms_epsilon` | 1e-5 (as f32: 9.999999747e-6) |
| `vocab_size` | 49,152 |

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
- *(Phase 2)* keep our parser or switch to a crate; Phase 1 only needs ours.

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
(DESIGN.md, *Determinism and editions*). No FMA, no relaxed SIMD, no libm.

- **f16 → f32 and f32 → f16:** our own bit conversions (round to nearest even), since Rust's
  `f16` isn't stable.
- **`quantize_q8_0`** (ggml's `quantize_row_q8_0`), per block of 32: `amax = max |x_j|`;
  `d = amax / 127`; `id = d ≠ 0 ? 1/d : 0`; `q_j = round(x_j × id)`; the block stores
  `f16(d)`. Rounding is **ties to even** (WASM `f32x4.nearest`, Rust `round_ties_even`), as in
  ggml's x86 SIMD path; ggml's scalar reference uses `roundf` (ties away), so ties can differ from
  llama.cpp's scalar build. `id` comes from the unrounded `d`, as in ggml.
- **Q8_0 dot** (ggml's `vec_dot_q8_0_q8_0`): per block, the integer sum `Σ qx_j × qy_j` (exact in
  i32, so any order); then `sum += sumi as f32 × (dx × dy)`, **blocks in order**, in f32.
- **Matvec:** one Q8_0 dot per output row. SIMD vectorizes **across rows** (each lane a different
  row, each still summing its blocks in order) and within a block's integer sum; threads split
  rows. Results are identical for any lane or thread count. *(Phase 1: is that fast enough, or does
  a fixed lane-striped block order pay off?)*
- **RMSNorm** (ggml's): `Σ x²` accumulated in f64 in index order, `mean = Σ / n`,
  `scale = 1 / sqrt(mean + eps)` in f32 (`sqrt` is exact IEEE in WASM and natively); `x × scale`,
  then `× weight`.
- **RoPE:** llama.cpp's normal mode (adjacent pairs `(2i, 2i+1)`, the converter having permuted
  Q/K): `θ_i = pos × base^(−2i/64)` for i in 0..32, rotate each pair by `θ_i`. The 32 angles and
  their `sin`/`cos` are computed per token with our own f64 functions *(Phase 1: exactly which, and
  how `base^(−2i/64)` is formed)*, then the rotation is in f32.
- **Attention,** per query head (head `h` reads KV head `h / 3`): `q` quantized to Q8_0; score
  per cached position `s_t = dot_q8_0(q, k_t) × 0.125` (1/√64, exact); softmax over `t = 0..=pos`:
  `m = max s`, `e_t = exp(s_t − m)`, `S = Σ e_t` in position order, `w_t = e_t / S`; output
  `o = Σ w_t × dequantize(v_t)` in position order, f32. At context 4,096 this is about as much
  work as all the weight matvecs, so it matters for speed.
- **`exp`:** ours, the f32 kernels' own *(Phase 1: an f32 port of the coder's `dexp` scheme, or
  `dexp` itself in f64; one call per cached position per head per layer, ~1.1 M per token at
  4,096)*. The coder keeps its f64 `dexp` (DESIGN.md, *Coder*).
- **SiLU:** `x / (1 + exp(−x))`.

## KV cache

Q8_0, allocated once for 4,096 positions: per layer, K and V, 3 KV heads × 64 values = 6 Q8_0
blocks (204 bytes) each per position, so 30 × 2 × 204 = 12,240 bytes per token, 50.1 MB in all.
Layout `[layer][K|V][kv head][position][2 blocks]`, so a head's keys are contiguous and
attention streams through them. Written once per token (K after RoPE), then only read. The f32
reference path has its own f32 cache.

## Checks and measurements (Phase 1)

- **Logits against llama.cpp:** a `tools/` command dumps llama.cpp's logits (the pinned build's
  `llama.dll` through ctypes, as `measure.py` does) for a token sequence starting at token 0,
  with the token ids, into `.cache/`. Q8_0 GGUF with a Q8_0 KV cache and flash attention (what
  `measure.py` measured), F32 GGUF with f32 everywhere. `likely logits` reads the same ids and
  compares: max |Δlogit|, KL divergence, top-1 and top-5 agreement per position.
- **Bits per token:** `likely ppl` does what `llama-perplexity` does (chunks of 4,096 tokens, BOS
  first, the second half of each chunk scored) on the same corpus tokens, tokenized by llama.cpp
  (the tokenizer is Phase 2), so the result compares directly with `measure.py`'s.
- **Logit fingerprint:** 32-bit FNV-1a over the bit patterns of every logit at every step.
  Native vs WASM must match exactly. It checks the forward pass alone; Phase 2 adds the coder's
  fingerprint (DESIGN.md, *Coder*) on top.
- **Speed:** `likely bench` and the harness page: fill the KV cache to depth `n`, then time 20
  single-token steps; `n` = 16, 1,024, 4,096.

## WASM build

- `wasm32-unknown-unknown` with `-C target-feature=+simd128`; kernels use `core::arch::wasm32`
  SIMD128 intrinsics behind `cfg(target_feature = "simd128")`, with a scalar path in the same
  order (tests check both agree).
- **Threads** need `+atomics,+bulk-memory` and a `core`/`alloc` rebuilt with them, which on our
  pinned stable toolchain means `-Zbuild-std` (nightly or `RUSTC_BOOTSTRAP`) *(Phase 1: whether
  that's acceptable for an edition build, or WASM stays one thread)*.
- **Runs in:** Deno or Node (no browser), and Chrome and Firefox through the bench page `engine/web/`, served
  with COOP/COEP (as `poc/serve.py` does) with the GGUF from `.cache/weights/`.

## Phase 1 results

*(Filled in by Phase 1: agreement, bits per token, fingerprints, ms/token, peak memory, and the
go/no-go, whose decision is recorded in DESIGN.md, Engine.)*
