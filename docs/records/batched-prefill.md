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
| 16 | 17.60 | 11.31 | 7.73 | 6.38 | 5.96 | 5.88 | 5.96 | 5.66 |
| 1,024 | 19.57 | 15.36 | 10.90 | 10.05 | 9.79 | 8.78 | 8.54 | 8.36 |
| 3,968 | 27.86 | 22.70 | 19.58 | 19.75 | 18.13 | 17.85 | 17.24 | 17.16 |

At 16 a find runs 2–3× faster near the start of a text and 1.6× near the cap, where attention
(not batched) dominates. Past 16 the gain is under 5%. Run to run, single figures move by about
1 ms/token at depth 16 and by up to 3 near the cap; the shape of each row holds.

**Tile size** (weight bytes each tile of rows holds while every token of the batch goes through
it), batch 16: 16 KB, 32 KB and 128 KB are within 0.5 ms/token of each other (5.76–5.89 at depth
16, 8.64–9.12 at 1,024), within the run-to-run noise. 32 KB kept.

**One-token steps** (the decoder's path) are unchanged against `main`: 14.5–17.4 ms/token at depth 16
on both, run to run, and the same 200.6 MB of WASM memory.

## Native, scalar

ms/token:

| Threads | Depth | 1 | 4 | 8 | 16 | 32 |
|---|---|---|---|---|---|---|
| 1 | 16 | 11.13 | 10.39 | 9.96 | 9.84 | 9.79 |
| 1 | 1,024 | 16.21 | 15.29 | 14.88 | 15.32 | 15.54 |
| 4 | 16 | 6.64 | 3.98 | 3.39 | 3.06 | 2.92 |
| 4 | 1,024 | 11.71 | 8.67 | 7.98 | 7.82 | 7.54 |

On one thread the scalar integer dot is compute-bound, so reading the weights once per batch
saves almost nothing. On four threads batching also spreads each fork and join over the batch.
The four-thread figures vary by up to 50% between runs on this machine (batch 1 at depth 1,024:
6.8–12.0), so only their ratios mean much.

## Scratch

Per token in the batch, 135M: 229,072 bytes, of which 196,608 are its logits (49,152 × f32); the
rest is the activations and their quantized copies. A batch of 16 takes 3.67 MB, inside the ~5 MB
the budget leaves ([0026](../decisions/0026-memory-budget.md)); 24 would take 5.5 MB.
