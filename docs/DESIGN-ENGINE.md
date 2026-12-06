# The Likely Library: engine and memory design

The engine's design decisions: why it is our own, what it must do (API, worker protocol, loading)
and how memory is budgeted, with the options rejected on the way. Part of the design
([DESIGN.md](DESIGN.md)). How the engine does it (kernels, operation order, layouts, validation)
is in [ENGINE.md](ENGINE.md), the engine's own reference.

## Engine

Our own forward pass in Rust, compiled natively and to WASM: about `llama2.c`'s `runq.c` in size
(1–2k lines). Quantization, coder and tokenizer are in the same crate. How it computes, down to
the operation order, is in [ENGINE.md](ENGINE.md).

- **Our own engine it is:** the Phase 1 spike said go ([ENGINE-SPIKE.md](ENGINE-SPIKE.md)), so
  the fallback below isn't needed.
- **WASM stays one thread:** it is fast enough (ENGINE-SPIKE.md), and threads would need an
  unstable `-Zbuild-std` build for every edition.
- **Rejected spike criterion: "mean KL to llama.cpp's Q8_0 run at most a tenth of its KL to F32".**
  No engine meets it without copying ggml's exact float order (FMA, 8-lane AVX2 sums), which
  we refuse for determinism. A last-bit difference eventually lands an activation on a Q8_0
  rounding near-tie (on token 0, first in layer 3: [ENGINE-SPIKE.md](ENGINE-SPIKE.md)); one value then
  moves by a whole quantization step, and from there the two runs carry independent rounding
  noise, as far apart as each is from f32. The criterion now checks agreement up to the first
  differing rounding, and that our quantization is no worse than llama.cpp's against f32
  (ENGINE-SPIKE.md, *Criteria*).

- **KV cache in WASM memory, appended in place:** attention only reads it. (The POC's slowdown with
  depth was the off-the-shelf design copying the whole cache every token.)
  - **Rejected expectation: ms/token flat with depth** (the spike's first go criterion). Without
    the copy the POC's slowdown goes, but attention still reads every cached position, about as
    much work as the weights at 4,096, so time per token still grows with depth. The criterion is
    now ≤ 30 ms/token at 4,096, growing through attention only (ENGINE-SPIKE.md, *Criteria*).
- **Native build, same bits:** a CLI for test vectors, bulk encoding and offline checks of any
  address.
  - **Rejected: our own binary formats for the reference files** (the spike's `LKLOG`/`LKTOK`:
    a magic, counts, then raw arrays, parsed by hand with no bounds checks). Replaced by `.npy`:
    numpy writes and reads it, any tool can look inside, and the CLI's reader checks every
    length, so a bad file is an error rather than a panic. Reference files: ENGINE.md,
    *Validation*.
- **A tiny test model in the repo** (ENGINE.md, *Validation*), so every change runs the forward
  pass against llama.cpp with no download. Rejected for it:
  - **SmolLM2's own tokenizer:** its 49,152 tokens and merges are 1.8 MB of metadata, and the
    embedding grows with them. A byte-level vocabulary of 300 still loads in llama.cpp; the
    tokenizer's tests use the real GGUF.
  - **SmolLM2's head size (64) and 3:1 GQA:** about three times the size. Head size 32 and 2:1
    still exercise GQA and every kernel; two Q8_0 blocks per head are covered by the real model.
  - **numpy's random generators:** numpy doesn't promise their streams across versions. Python's
    `random.Random` does, for `random()`.
  - **A golden fingerprint from llama.cpp:** its float order isn't ours, so its logits agree only
    to about 1e-6. The fingerprint is our engine's; llama.cpp's logits are checked to a tolerance.
  - **An F32 copy for the f32 reference path:** that path only checks the engine, against the real
    model; not worth a second file.
- **Crates where they're as good:** our own code only where a crate can't give what an edition
  needs (`no_std`, fixed operation order, bits written down in our docs); each case and its
  reason is in ENGINE.md, *Our own code, and why*.
- **GGUF loader:** ours or a light crate; parsing doesn't touch the numerics.
- **API, deliberately thin:** `Document { open(address), step() -> (bytes, bits) }`,
  `encode(text) -> address`, `fingerprint`. Pages are the app's business, not the engine's.
- **Runs in a Web Worker** with a pull-based protocol: `load` (progress), `open(addr)`, `next`
  (streams `{bytes, bits}` per token), `stop`, `find(text)`, `selftest`. The UI thread never
  blocks.
- **Tokens are bytes, not characters:** a byte-level token can hold part of a UTF-8 character
  (emoji, CJK). The app decodes the stream with a standard `TextDecoder` in streaming mode, which
  holds back incomplete characters; bits stay per token.
- **Loading:** the GGUF is streamed straight into the pre-allocated WASM memory and hashed there
  (streaming SHA-256), so it's never held twice and no whole-file buffer is needed for the hash.
- **Fallback:** llama.cpp/ggml built to WASM (our own build, or wllama), same GGUF, full logits
  through a small C binding. Same in-memory KV cache, but we'd be pinning someone else's code
  paths. Used only if the spike says no.
- **Ruled out:** ONNX Runtime Web (keeps the KV copy, determinism left to its kernels); candle
  (its matrix-multiply library picks kernels by itself; even as a GGUF loader alone it would pull
  in all of `candle-core`); WebGPU engines (results vary by GPU and driver).

## Memory

**Context and memory are decided by peak memory, not deep-page speed.** Deep pages may be slow;
the reader decides whether to keep pressing NEXT.

- **Context 4,096 tokens** (the cap; after launch, also the rolling window); why, in DESIGN-MODEL.md.
- **One KV slot:** only the current document keeps decoder state; opening another document
  reuses it, and so do find and self-test (the open document keeps its text). Caching other
  documents' state would cost a full KV each for little gain.
- **Retrieved text is kept** for documents visited this session (tiny). Going back shows it
  instantly; NEXT past it decodes that document again from the start.
- **Allocated once at load:** weights plus the one KV slot. WASM memory never shrinks, so a fixed
  pool makes peak memory independent of what the reader does, and a device that can't afford it
  fails on the boot screen, not mid-document.
- **Peak ≈ weights + one KV slot + scratch** (activations, logits, find's batch buffers). The KV
  slot in Q8_0 is 50.1 MB at 4,096 for 135M (layout: ENGINE.md, *KV cache*; the POC's fp32 KV
  was ~190 MB). The other candidates are in MODEL-CHOICE.md.
- **Budget: 200 MB peak** (decided after the Phase 0.5 choice): weights, KV and scratch together.
  135M Q8_0 takes 144.8 + 50.1 = 194.9 MB before scratch, so scratch gets ~5 MB. A one-token step
  needs well under 1 MB (logits are 49,152 × 4 bytes = 0.2 MB), so it fits. Two things have to
  hold:
  - **Batched find** is sized to fit: full logits alone are 0.2 MB per token in the batch.
  - **No second copy of the weights** (Engine, *Loading*): holding the GGUF whole in a JS buffer
    first would add 145 MB at load.
