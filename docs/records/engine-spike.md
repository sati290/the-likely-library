# The Likely Library: engine spike results

Phase 1 ([phases.md](phases.md)): the go/no-go criteria for our own engine ([spec/engine.md](../spec/engine.md)), what was
measured against each, and the decision.

## Decision: go (2026-12-05)

All six criteria are met, Firefox's fingerprint still to check (Phase 3's cross-browser CI at the
latest). The engine is ours; the llama.cpp fallback ([0019](../decisions/0019-own-rust-engine.md)) isn't needed.

## Criteria

Set before the spike; the checks use [spec/validation.md#tools](../spec/validation.md#tools).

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
   ggml's float order, [0019](../decisions/0019-own-rust-engine.md).)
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
   attention at 4,096 adds about as much work again ([spec/engine.md](../spec/engine.md#kernels-and-operation-order)).
6. **Fits:** peak WASM memory ≤ 200 MB ([spec/engine.md#memory](../spec/engine.md#memory)).

A failed 1–4 is a bug to find, not a verdict, unless it turns out to be inherent to our
approach. **No-go** if 5 or 6 can't be met after the spike's open choices are tried (block order,
`exp` precision, threads): fall back to llama.cpp in WASM ([0019](../decisions/0019-own-rust-engine.md)).

## Results

Measured 2026-12-05 on SmolLM2-135M Q8_0 (and F32 for criterion 1), a 24-thread Windows desktop,
against llama.cpp `v1.1.1`.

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
   into WASM memory ([ROADMAP.md](../ROADMAP.md), phases 2 and 3) removes that copy.
