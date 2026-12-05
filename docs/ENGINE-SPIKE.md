# The Likely Library: engine spike results

Phase 1's data: each go/no-go criterion of [ENGINE.md](ENGINE.md) (*Validation*, *The spike's
go/no-go*) with what was measured, and the decision.

## Decision: go (2026-12-05)

All six criteria are met, Firefox's fingerprint still to check (Phase 3's cross-browser CI at the
latest). The engine is ours; the llama.cpp fallback (DESIGN.md, *Engine*) isn't needed.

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
   into WASM memory (ROADMAP, phases 2 and 3) removes that copy.
