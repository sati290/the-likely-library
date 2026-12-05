# The Likely Library: engine

How the Rust engine (`engine/`) works, down to the operation order: the detail that would crowd
[DESIGN.md](DESIGN.md). DESIGN.md says *what* the engine must guarantee and *why* (*Coder*,
*Engine*, *Determinism and editions*, *Model and weights*, *Memory*); this file says *how*. The plan
and its status are in [ROADMAP.md](ROADMAP.md).

**Status:** Phase 1 (engine spike) done, except the Firefox check (*Spike results*). Its open
choices are settled below. Rejected ideas go in DESIGN.md, not here.

## Crates

| Crate | Kind | What |
|---|---|---|
| `likely-engine` | `no_std` + `alloc` | GGUF parsing, kernels, forward pass, KV cache; later coder and tokenizer |
| `likely-cli` | native binary (`likely`) | `info`, `logits`, `compare`, `ppl`, `bench`, `fingerprint`, `trace`; later `decode`, `encode` |
| `likely-wasm` | `cdylib` | The WASM build: raw `extern "C"` exports for now, for the bench page; Phase 3 moves it to `wasm-bindgen` and adds the worker |

The spike builds the foundation the later phases extend, not a prototype: if it says go, Phase 2
carries on from this code.

## Model shape

The engine follows llama.cpp's conventions for these files: tensor names, metadata keys, and
Q/K weights already permuted by its converter for RoPE. The shape is read from the GGUF metadata
(`llama.*` keys), never hard-coded; the engine refuses a file whose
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
- *(Phase 2)* keep our parser or switch to a light crate (`ggus`, `gguf-rs`); the spike only
  needs ours.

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
  rows' sums transposed into one vector, then the scale step lane-wise. Fast enough (*Spike
  results*), so no lane-striped block order.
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
  (`LLAMA_ATTN_ROT_DISABLE` turns it off). It buys nothing measurable here (DESIGN.md, *Explored
  and rejected*), so we don't; our reference dumps run llama.cpp with it off.
- **`exp`:** ours, in f32, the coder's `dexp` scheme cut down: 0 below −87 and +∞ above 88
  (so `2^k` is always a normal f32); `k = round_even(x / ln 2)`, `r = (x − k·LN2_HI) − k·LN2_LO`
  (`LN2_HI` with 16 significant bits, so `k·LN2_HI` is exact), Taylor to r⁷ by Horner, times
  `2^k` built from bits; within 2 ulp. SIMD does the same operations lane by lane. One call per
  cached position per head per layer, ~1.1 M per token at 4,096. The coder keeps its f64 `exp`
  (*Coder*).
- **SiLU:** `x / (1 + exp(−x))`.

## KV cache

Q8_0, allocated once for 4,096 positions: per layer, K and V, 3 KV heads × 64 values = 6 Q8_0
blocks (204 bytes) each per position, so 30 × 2 × 204 = 12,240 bytes per token, 50.1 MB in all.
Layout `[layer][K|V][kv head][position][2 blocks]`, so a head's keys are contiguous and
attention streams through them. Written once per token (K after RoPE), then only read. The f32
reference path has its own f32 cache.

## Coder

Bit for bit as `dexp`, `quantize` and `fnv` in the POC (`poc/coder.js`, `poc/library.js`), the
reference the port is tested against on synthetic frequency tables (why each choice, DESIGN.md,
*Coder*):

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

Two jobs: decide the spike's go/no-go, then keep the engine correct and deterministic from Phase 2
to the freeze and after. "Correct" means close to llama.cpp on the same GGUF (an independent
implementation on identical weights); "deterministic" means bit-identical everywhere, which is
what an edition needs.

### Tools

- **llama.cpp reference dumps:** `tools/reference.py` (the pinned build's `llama.dll` through
  ctypes, as `measure.py` does) tokenizes each corpus slice as llama-perplexity does, and writes
  llama.cpp's logits for the first 512 tokens, one token at a time from token 0, into
  `.cache/reference/`: the Q8_0 GGUF with a Q8_0 KV cache and flash attention, its KV rotation
  off (*No KV rotation*), and the F32 GGUF with f32 everywhere. Until the tokenizer exists
  (Phase 2), these ids are also the engine's input. `reference.py trace` runs token 0 through
  both engines and compares every intermediate tensor (`likely trace`, llama.cpp's eval
  callback).
- **`likely logits`** runs the same ids and compares per position: max |Δlogit|, KL divergence,
  top-1 and top-5 agreement.
- **`likely ppl`** does what `llama-perplexity` does (chunks of 4,096 tokens, the first token
  replaced by BOS only if the vocabulary asks for it, which SmolLM2's doesn't; the second half of
  each chunk scored) on the same tokens, so it compares with `measure.py`'s
  numbers chunk for chunk.
- **Logit fingerprint:** 32-bit FNV-1a over the bit patterns of every logit at every step: the
  forward pass alone. The coder's fingerprint (*Coder*) adds the frequency tables on top from
  Phase 2.
- **`likely bench`** and the bench page: fill the KV cache to depth `n`, then time 20
  single-token steps; `n` = 16, 1,024, 4,076 (so the timed steps end at 4,096).

### The spike's go/no-go

**Go** when all of these hold:

1. **The architecture is right:** our f32 path against llama.cpp on the F32 GGUF, a few hundred
   tokens from token 0: top-1 agreement everywhere except where llama.cpp's two best logits are
   closer than the max |Δlogit| at that position, and max |Δlogit| at the level of float summation order.
2. **The quantization matches ggml's:** our Q8_0 path against llama.cpp's Q8_0 run (KV rotation
   off). On token 0, every intermediate tensor agrees at the level of float summation order up
   to the first Q8_0 activation rounding that differs, and that one is a near-tie. Over the
   dumps, our KL to llama.cpp's F32 run is no larger than llama.cpp's own Q8_0 run's (within
   10%), and top-1 disagreements with llama.cpp's Q8_0 run happen only at near-ties, as above.
   (Rewritten during the spike: the first version can't be met by any engine that doesn't copy
   ggml's float order, DESIGN.md, *Engine*.)
3. **Bits per token match:** `likely ppl` within 0.005 bits/token of `llama-perplexity` with a
   Q8_0 KV cache, per corpus slice, on the same chunks: a few chunks per slice are enough,
   against llama-perplexity's running estimate after those chunks (for scale, a Q8_0 instead of
   f16 KV cache costs 0.002).
4. **Bit-identical:** the logit fingerprint over 4,096 steps is the same natively, in Deno or
   Node, in Chrome and in Firefox; scalar and SIMD kernels agree; 1 and 4 threads agree
   (natively, and in WASM if threads build).
5. **Fast enough:** WASM, 1 thread, ≤ 30 ms/token at depth 4,096 (the POC's fit gives ≈ 88).
   Time grows with depth only through attention, never through copying: ms/token is linear in
   depth, and a profile at 4,096 puts the rise from depth 16 in attention. Estimate: reading
   every weight once per token bounds one thread at roughly 10–15 ms/token (145 MB), and
   attention at 4,096 adds about as much work again (*Kernels and operation order*).
6. **Fits:** peak WASM memory ≤ 200 MB (DESIGN.md, *Memory*).

A failed 1–4 is a bug to find, not a verdict, unless it turns out to be inherent to our
approach. **No-go** if 5 or 6 can't be met after the spike's open choices are tried (block order,
`exp` precision, threads): fall back to llama.cpp in WASM (DESIGN.md, *Engine*).

### Correctness from Phase 2 on

Fast tests run on every change with no download; the rest need the real GGUF (cached in CI).

- **Kernels, without a model:** f16 ↔ f32 over all 65,536 f16 values and the f32 edge cases;
  `quantize_q8_0` on ties, zeros and extremes; scalar vs SIMD (SIMD under a WASM runtime) on
  random inputs, bit for bit; `exp`, `sin`, `cos` against the f64 values to a stated error.
- **Coder, without a model:** vectors from `coder.js` on synthetic frequency tables (intervals,
  decoded symbols, shortest addresses, fingerprints), the coder's `exp` bit for bit against
  `dexp`.
- **Tiny test model** (2 layers, small vocab, random weights from a fixed seed, a few KB in the
  repo): forward pass and KV cache in milliseconds, against golden logits from llama.cpp run on
  the same file once, and its logit fingerprint.
- **Tokenizer:** vectors against HF `tokenizers` (Unicode, CJK, emoji, code, whitespace runs);
  detokenizing gives back the input bytes.
- **Real model:** the spike's checks 1–3 stay as regression tests (on fewer tokens); golden
  logit and coder fingerprints at 256 / 1,024 / 4,096 tokens for fixed addresses; round trips
  (empty, Unicode, gibberish, cap-length or past W): encode, decode, same text, and the shortest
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

## Spike results

Measured 2026-12-05 on SmolLM2-135M Q8_0 (and F32 for criterion 1), a 24-thread Windows desktop,
against llama.cpp `v1.1.1`. The decision is in DESIGN.md, *Engine*.

1. **Met.** f32 path vs llama.cpp F32, 512 tokens per slice (1,536 positions): max |Δlogit|
   0.0004, mean 1.6e-5, KL 4.5e-11, top-1 1,536/1,536, top-5 1,536/1,536.
2. **Met** (as rewritten). Token 0: every tensor within ~2e-7 (relative) of llama.cpp through
   layer 2; the first rounding that differs is in layer 3's FFN input, 16.500292 vs 16.499857
   (`reference.py trace`). Over the dumps: our KL to llama.cpp F32 is 5.61e-3, llama.cpp Q8_0's
   own is 5.73e-3 (5.72e-3 with its rotation on); against llama.cpp Q8_0 our KL is 4.9e-3 and
   every top-1 disagreement (59 of 1,536) is at a near-tie.
3. **Met.** Running estimate after 4 chunks of 4,096, ours vs llama-perplexity (Q8_0 KV,
   rotation off; with rotation on as Phase 0.5 measured it): wiki 12.8421 vs 12.8429 (12.8459),
   fiction 14.9294 vs 14.9070 (14.9230), code 3.9850 vs 3.9888 (3.9840): at most 0.0022
   bits/token apart (0.0006 from the rotation-on runs).
4. **Met in everything available; Firefox not checked** (not installed here). The fingerprint
   over 4,096 greedy steps from token 0 is `26a6fec8` natively with 1 and 4 threads, in Deno
   2.7.8 with the scalar and the SIMD128 builds, and in Chromium 156 (the bench page).
5. **Met.** ms/token at depth 16 / 1,024 / 4,076 (20 steps each):

   | Where | 16 | 1,024 | 4,076 |
   |---|---:|---:|---:|
   | WASM SIMD, Chromium 156, 1 thread | 13.4 | 16.4 | **24.3** |
   | WASM SIMD, Deno 2.7.8, 1 thread | 15.1 | 17.6 | 26.2 |
   | Native, 1 thread | 9.8 | 14.5 | 30.9 |
   | Native, 4 threads | 4.4 | 11.4 | 21.1 |
   | WASM scalar, Deno (4,096-step average) | | 85 | |

   No profile was taken: the rise is attention's by construction (nothing is copied per token,
   the KV cache is appended in place, and attention is the only work that grows with depth), and
   the timings are near-linear in depth (Chromium: 3.0 µs per position from 16 to 1,024, 2.6 from
   1,024 to 4,076). Natively the matvecs are scalar code
   (auto-vectorized), hence native attention is slower than WASM's SIMD at 4,096. Two steps got
   WASM there: attention scores as a SIMD matvec over the head's keys (it was a scalar dot per
   position), and the i16 matvec (*Kernels and operation order*; it took depth 16 from 16.6 to
   15.1 and 4,076 from 30.1 to 26.2 in Deno).
6. **Met.** WASM memory 196.9 MB with the KV cache for 4,096 positions (weights 144.8, KV 50.1,
   the rest scratch, the f16 table and the allocator). Not counted: the bench page and the Deno
   runner also hold the whole GGUF in a JS buffer while loading (≈ 340 MB at peak); streaming it
   into WASM memory (ROADMAP, phases 2 and 3) removes that copy.
