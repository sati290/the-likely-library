# The Likely Library: proof of concept

What the POC (`poc/`) was, what it measured and what it ruled out. Part of the design
([DESIGN.md](DESIGN.md)).

## The POC

`poc/` is the proof of concept: plain JS on Transformers.js 3.8.1 (ONNX Runtime Web
1.22-dev, WASM, 1 thread) with SmolLM2-135M q8 from `onnx-community/SmolLM2-135M-ONNX` at
revision `d0ae6834…` (edition `v1-poc`; addresses won't carry over to the real app).

- `index.html` (UI), `library.js` (model, one-token stepper, `Document`, `encode`/`decode`,
  `EDITION`), `coder.js` (`dexp`, quantization, coder, base32), `bench.html` (benchmark:
  `?threads=N&tokens=…&dtype=…&addr=…`, tok/s plus a fingerprint every 256 tokens), `serve.py`
  (static server with COOP/COEP, needed for `threads > 1`).
- Run `python -m http.server 8765 --bind 127.0.0.1` in the repo root and open
  `http://127.0.0.1:8765/poc/`.

### What it taught us

- **Batch shape changed the logits.** The q8 ONNX file quantizes activations per batch, so a
  5-token batch and 5 single steps differed by about 1.0 in a logit: one token per call, always.
- **`Math.exp`/`Math.log` may differ between browsers** (JS lets engines approximate them), hence
  `dexp`. `Math.log2` was used only for displayed bit counts.
- **WebGPU was ruled out** for the mapping: GPU float results vary by vendor and driver.
- **Decoding on the main thread needs a yield per token** (a `MessageChannel` task; `setTimeout`
  adds a 4 ms clamp), or there's no repaint and no STOP. The worker makes this go away.
- **Transformers.js 4.x didn't work:** its ONNX Runtime rejected this export's
  `GroupQueryAttention` with an empty KV cache.

### Baseline measurements

Chromium-based browser (Claude desktop app), Windows, 1 thread. These are the numbers the engine
spike compares against.

- **About 44 tok/s on page 1 (≈ 6 s), slowing with depth:** pages 1 → 10 ran at 43.6, 40.6, 32.9,
  29.7, 26.8, 24.2, 22.1, 20.4, 19.0, 17.8 tok/s.
- **Profile** (KV cache built to a given context, then 20 single-token steps):

  | Context | ms/token | KV cache (fp32) |
  |---|---|---|
  | 16 | 20.7 | 2 MB |
  | 512 | 27.1 | 25 MB |
  | 1,024 | 34.0 | 48 MB |
  | 2,048 | 51.8 | 95 MB |
  | 3,072 | 71.3 | 142 MB |

  ≈ 20.5 ms + 16.5 µs per context token (so ≈ 88 ms at 4,096), nearly all inside the model call. **Cause: copying the KV
  cache.** Each step ONNX Runtime Web copies the whole cache from JS into WASM memory, concatenates
  past + new into a fresh tensor, and copies the result back out (a 142 MB copy took 14–18 ms; three
  of them explain most of the +50 ms at 3,072). Its WASM backend can't keep outputs in WASM memory.
- **4 threads:** deterministic (same fingerprints as 1 thread up to 1,024 tokens) but no real gain
  (48.6 vs 43.7 tok/s on page 1, 29.7 vs 30.0 at 1,024): single-token matrix-vector work splits
  poorly, and threads don't touch the copies.
- **fp16 KV** (`q4f16` variant): unusable, not done with 256 tokens after 2½ minutes (no native
  fp16 arithmetic in WASM).
- **Costs** (edition `v1-poc`; cost = −log₂ P, the address is a few bits longer): `Hello world`
  costs 39 bits, address 8 characters; `the the …` (8×) 83 bits; a random 17-character string
  156 bits; the self-test sentence (121 characters) 160 bits, address 33 characters, fingerprint
  `b04b7094`. A random 256-token page cost 747–2,370 bits over eight samples. One random document ran 2,560 tokens (13,842 bits) without end-of-text.
- **Round trips** were exact for every tested text (empty, Unicode/CJK/emoji/tabs, code,
  gibberish), including a 540-token, 3-page text whose pages joined back with no broken
  characters (2,995-bit address for a 2,993.4-bit cost).
- Not checked: Firefox and Safari fingerprints.

### Explored and rejected

Built and measured; the code is at git tag `experiments-snapshot`.

- **Page ordering (First / Prev / Next):** addresses ordered shortlex over canonical bitstrings
  (a bijection with the natural numbers: the points 0, ½, ¼, ¾, ⅛, …). Order turned out unrelated
  to likelihood: positions 1–23 cost 1,100–2,500 bits, the same as random pages, because once an
  address's bits are used up the point's position in the shrinking interval behaves like a random
  number. Neighbouring long addresses differ only in the last token or two, and neighbouring short
  ones are unrelated samples, so neither is worth browsing.
- **Interval addressing:** the address as the dyadic interval `[v/2ⁿ, (v+1)/2ⁿ)`, the page holding
  only the tokens the whole interval agrees on, so cost never exceeds address length. Round trips
  were exact and addresses only a few bits over the cost, but the order starts with fragments
  (single first tokens), and a full 256-token page needs 800+ address bits. Dropped with the
  ordering.
- **Probability-sorted layout:** sub-intervals sorted by descending frequency, so the empty address
  became the greedy page (256 tokens for 127.6 bits, repetitive as predicted). Every other
  address was still a random sample; without an ordering it changes one address. Cost about 3 ms
  per step.
- **Other codes (not built):** Huffman (whole-bit codes add an estimated 10–25% to address
  length); rank + Elias-gamma (ignores actual probabilities, but browsers would only need to agree
  on the ranking: a fallback if cross-browser determinism had proved fragile); exact likelihood
  order (no random access).
