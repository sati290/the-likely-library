# Batched prefill: measurements

Phase 2's batched prefill for find ([spec/engine.md#forward-pass](../spec/engine.md#forward-pass)):
ms/token against batch size, which set the encoder's batch of 16 and the tile size.

## Setup (2026-12-08)

135M Q8_0 (the dev edition's GGUF), on a Windows 11 desktop. Each figure is the mean over 128
tokens run in batches of the given size, after filling the KV cache to the given depth:

- **WASM, SIMD128, one thread** (the app's case): Deno, `web/run.js … prefill`.
- **Native, scalar:** `likely bench --batch …`, on 1 and 4 threads.

Batched logits equal one-token steps bit for bit in every build
([spec/validation.md#tests](../spec/validation.md#tests)), so these figures are speed alone.

## WASM, SIMD128, one thread

ms/token:

| Depth | 1 | 2 | 4 | 8 | 12 | 16 | 24 | 32 |
|---|---|---|---|---|---|---|---|---|
| 16 | 14.74 | 9.90 | 7.43 | 6.17 | 5.72 | 5.53 | 5.37 | 5.36 |
| 1,024 | 17.32 | 12.86 | 10.17 | 8.95 | 8.57 | 8.35 | 8.19 | 8.04 |
| 4,000 | 29.17 | 23.32 | 19.34 | 18.13 | 18.13 | 19.40 | 17.44 | 17.16 |

At 16 a find runs 2.7× faster near the start of a text and 1.5× near the cap, where attention
(not batched) dominates. Past 16 the gain is under 5%.

**Tile size** (weight bytes each tile of rows holds while every token of the batch goes through
it), batch 16: 16 KB, 32 KB and 128 KB are within 0.5 ms/token of each other (5.76–5.89 at depth
16, 8.64–9.12 at 1,024), within the run-to-run noise. 32 KB kept.

**One-token steps** (the decoder's path) are unchanged against `main`: 14.5–17.1 ms/token at depth 16
on both, run to run, and the same 200.6 MB of WASM memory.

## Native, scalar

ms/token:

| Threads | Depth | 1 | 4 | 8 | 16 | 32 |
|---|---|---|---|---|---|---|
| 1 | 16 | 10.00 | 10.12 | 9.92 | 9.84 | 9.81 |
| 1 | 1,024 | 15.36 | 15.54 | 15.08 | 14.57 | 14.64 |
| 4 | 16 | 6.47 | 4.29 | 3.39 | 3.22 | 3.21 |
| 4 | 1,024 | 12.18 | 5.91 | 5.58 | 5.35 | 5.27 |

On one thread the scalar integer dot is compute-bound, so reading the weights once per batch
saves almost nothing; on four threads batching also spreads each thread's start-up over the batch.

## Scratch

Per token in the batch, 135M: 229,072 bytes, of which 196,608 are its logits (49,152 × f32); the
rest is the activations and their quantized copies. A batch of 16 takes 3.67 MB, inside the ~5 MB
the budget leaves ([0026](../decisions/0026-memory-budget.md)); 24 would take 5.5 MB.
