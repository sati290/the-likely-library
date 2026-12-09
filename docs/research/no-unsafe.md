# No `unsafe`: measurements

Speed before and after the engine dropped `unsafe` ([0035](../decisions/0035-no-unsafe-engine.md)):
the SIMD kernels, threads through the new `Parallel`, and the zeroed load buffer.

## Setup (2026-12-08)

The 135M Q8_0 GGUF (the dev edition's), on a Windows 11 desktop. *Before* is main at `a1f7c19`,
*after* is this change. The two builds ran alternately, and each figure is the mean of 3–5 runs.
Bits are unchanged in every build ([architecture.md#validation](../architecture.md#validation)), so
these figures are speed alone. Single runs move by about 0.5 ms/token at depth 16 and by up to
2 ms/token near the cap.

## WASM, SIMD128, one thread

Deno, `web/run.js … prefill 16,1024 1,16` (128 tokens after each depth; 4 runs) and `… bench`
(one-token steps; 3 runs). ms/token:

| Case | Before | After |
|---|---|---|
| prefill, depth 16, batch 1 | 14.97 | 14.15 |
| prefill, depth 16, batch 16 | 5.56 | 5.45 |
| prefill, depth 1,024, batch 1 | 17.78 | 16.93 |
| prefill, depth 1,024, batch 16 | 8.40 | 8.37 |
| bench, depth 16 | 14.43 | 14.08 |
| bench, depth 1,024 | 17.02 | 17.04 |
| bench, depth 4,076 | 26.24 | 25.78 |

The first safe version read each block's f16 scale with `u16::from_le_bytes([b[0], b[1]])`,
which compiled to two byte loads where the unsafe kernel had one 16-bit load. That version was
slower: depth 16, batch 16, 5.58 → 5.87 (5 runs), and 4–6% across the matvec-bound cases. A
hybrid with only the old matvec matched *before*, which isolated it. Reading the two bytes as one
array, `u16::from_le_bytes(*b.first_chunk::<2>().unwrap())`, gives the single load back, in the
scalar kernel too.

## Native, 4 threads

`likely bench GGUF --threads 4 --depth 16,1024 --steps 128 --batch 1,16`, 3 runs. ms/token:

| Depth, batch | Before | After |
|---|---|---|
| 16, 1 | 4.87 | 4.70 |
| 16, 16 | 2.98 | 3.00 |
| 1,024, 1 | 6.95 | 7.00 |
| 1,024, 16 | 4.69 | 4.71 |

## Load

A first version zeroed the 145 MB buffer in the engine (`try_reserve_exact`, then `resize`), where
`alloc_zeroed` gets zeroed pages free. `likely info` (native, whole process) took 109 ms before and
112 ms after (medians of 5). Deno, `run.js … fingerprint 1` (load and one step, whole process),
took 440 ms and 439 ms. Both differences are within run-to-run noise. The buffer now comes from the
caller ([0036](../decisions/0036-load-caller-buffer.md)), allocated with `alloc_zeroed` in WASM as
before, so the load is as it was.
