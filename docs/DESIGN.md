# The Likely Library: POC design notes

## Goal

A library of every possible text, browsable by address, in the spirit of Borges'
*Library of Babel*, with one change: address length follows a language model's
probabilities. Likely text sits at short addresses and noise is pushed out to
very long ones.

The mechanism is arithmetic coding driven by an LLM:

- **Address → page:** read the address as a bitstream and run the arithmetic
  *decoder*, using the model's next-token distribution at each step.
- **Text → address ("search"):** run the arithmetic *encoder* on the text; the
  address is the shortest bitstring that decodes back to it.
- **A text's shortest address ≈ −log₂ P(text) bits**, i.e. how surprising the
  model finds the text.

This is a throwaway proof of concept: point addresses, fixed-length pages,
token-id layout. Other designs were built and dropped; see
[Explored and rejected](#explored-and-rejected).

## Expected behaviour (and why)

- **Random addresses read like plausible text, not noise.** Decoding random bits
  is the same as sampling from the model at temperature 1. Gibberish exists, but
  only at long addresses.
- **The guarantee runs one way.** Every *text* gets an address about as long as
  its cost. A short *address*, however, is not a likely page: once its few bits
  are used up, the rest of the page is an ordinary random sample seeded by the
  address (see the rejected ordering below for the measurements).
- **The most likely texts are dull and repetitive.** The single most probable
  sequence is not a *typical* one. A loop pays a few bits to start and is then
  nearly free, while fluent text pays a steady few bits per token. Fluent text
  dominates as a category because there is so much of it, not because any one
  page is likely. Models over-predicting repetition strengthens the effect but
  doesn't cause it.

## Decisions

### Mapping
- An address is a base32 string (`0-9a-v`, 5 bits per character), read as the
  binary fraction `0.<bits>` followed by **implicit trailing zeros**. Any string
  in the alphabet is a valid address, and appending `0`s never changes the page.
- An address names a **document**: decoding runs until the end-of-text token or
  a cap of **4,096 tokens** (edition `v1-poc`; `v0-poc` stopped at 256). Search
  appends end-of-text unless the text reaches the cap.
- The cap exists because the KV cache costs about 46 KB per token (30 layers ×
  K,V × 3 heads × 64 × 4 bytes), so 4,096 tokens is about 190 MB. It also stays
  well inside the model's 8,192-position context, and decoding slows as the context grows.
- Every address has a document and every text (up to 4,096 tokens) has an address.
  The mapping isn't one-to-one: many addresses share a document, as in the original.
- Once a document has ended, the page shows its **shortest address**, which comes
  free from the decoder's final interval.

### Paging (presentation only)
- Documents are shown in **pages of 256 tokens**. Page size is not part of the
  mapping: changing it changes no address.
- A `Document` object (`library.js`) keeps the decoder state (model KV cache,
  coder interval, pending logits), so **Next generates the next page on demand**,
  continuing exactly where the decoder stopped. Generated pages stay cached in the
  object, so Prev and revisits are instant.
- The page cache keeps the **4 most recent documents** (LRU), each with its decoder
  state. An evicted document is regenerated from scratch if you come back to it.
  Because decoding is deterministic, the result is identical.
- `fillPage` checks for Stop only between tokens, so an interrupted page simply
  continues on the next Next. Tested: stopped page 2 at 61 tokens, resumed, and
  the page matched an uninterrupted decode exactly.
- The decode loop **yields to the event loop once per token** (via a
  `MessageChannel` task; `setTimeout` would add a 4 ms clamp). Without it the
  WASM model calls resolve without ever giving the browser a turn: no repaint,
  no Stop button, no streaming text. The yield costs no measurable speed.
- Page breaks are cut on characters of the full decoded text, not by decoding each
  page's tokens separately, so a character spanning two tokens (emoji, CJK) is
  never split across pages.
- The URL holds the page: `#a=<address>&p=<page>`. Opening a deep link generates
  pages up to `p`; if the document ends earlier, it shows the last page.
  Browser back/forward and the ← → keys flip pages.
- Sub-intervals are laid out in **token-id order**.
- **No ordering or Prev/Next.** Neighbouring long addresses differ only in their
  last bits, which only change the last token or two of a page; neighbouring
  short addresses are unrelated random samples. Neither is worth browsing.

### Model
- **SmolLM2-135M base**, **q8**, from `onnx-community/SmolLM2-135M-ONNX` at
  pinned revision `d0ae6834f1df45e0e95b5fdae95e536f9ca7cd3f` (~137 MB download).
- **Base, not instruct**: the library should hold general text, not assistant replies.
- Byte-level BPE tokenizer, vocab 49,152, so any input can be tokenized.
  Token 0 (`<|endoftext|>`) is both BOS and EOS.
- English-only is accepted for the POC.
- Swapping to SmolLM2-360M later is a one-line change, but it starts a new edition.

### Runtime
- **Transformers.js 3.8.1** (ONNX Runtime Web 1.22-dev), **WASM backend, 1 thread**.
- Not 4.x: the ONNX Runtime bundled with Transformers.js 4.3.2 rejects this
  export's `GroupQueryAttention` op when the KV cache is empty ("requires 1 past
  KV rows…"). Even `generate()` fails, with both repo revisions.
- In 3.x the forward pass returns `present.*` tensors; convert them with
  `model.getPastKeyValues(out, past)` before the next step.
- CPU/WASM rather than WebGPU, because addresses are permanent URLs and must
  decode identically for everyone. Plain WASM float math is deterministic;
  WebGPU results vary by GPU and driver.

### Determinism
These are the rules everything else depends on:
1. **Always one token per model call, for both encoding and decoding.** The q8
   file uses *dynamic activation quantization*: scales are computed over the
   whole input batch, so logits depend on batch shape. A 5-token batch and 5
   incremental steps differed by about 1.0 in a logit.
2. **No `Math.exp`/`Math.log` on the coding path.** JS lets engines approximate
   them, so Chrome, Firefox and Safari may differ. `coder.js` has its own `exp`
   (range reduction plus a degree-13 polynomial) using only `+ − × ÷` and
   `Math.round`, whose results are exactly specified. `Math.log2` is used only
   for the displayed bit counts.
3. **Probabilities are quantized to integers** before coding: total 2²⁴, every
   token gets frequency ≥ 1 (so every sequence is reachable). Overhead is about
   0.4% of the probability space. 16-bit tables would waste ~75% on the floor
   with a 49k vocabulary.
4. **Exact arithmetic coder in BigInt.** The interval `[low, low+range) / 2^K` is
   never truncated. When `range < 2^40` both are shifted up by 32 bits. The only
   rounding is `floor(range / T)`, done identically on both sides. The last symbol
   absorbs the remainder, so sub-intervals tile the interval completely and
   *every* point decodes.
5. **Edition pinning.** Model, revision, dtype, runtime version, thread count,
   page length and coder constants together define the library (`EDITION` in
   `library.js`, currently `v0-poc`). Changing any of them gives a different library.
6. **Cross-browser check:** the self-test prints an FNV fingerprint of every
   frequency table used. Run it in two browsers; the fingerprints must match.

## Files
The POC is in `poc/`; this note and the roadmap are in `docs/`.
- `poc/index.html`: UI (open address, random document, pager, find text, self-test)
  and the document cache. Address and page live in the URL hash (`#a=…&p=…`) so pages can be shared.
- `poc/library.js`: model loading, the one-token stepper, `Document` (on-demand pages),
  `encode` and `decode`, edition constants.
- `poc/coder.js`: deterministic `exp`, quantization, BigInt arithmetic coder, base32 addresses.
- `poc/bench.html`: benchmark/determinism tool. Decodes a fixed address with
  `?threads=N&tokens=…&dtype=…&addr=…` and prints tok/s plus a fingerprint every 256 tokens.
- `docs/design/`: the UI reference (`UI.md` spec, `crt.css`, `crt-layout.js`, `reference.html` with every
  state, `devices.html`, `snap.sh`, which writes `snaps/`, not tracked). Static, fake data; not wired to the library yet.
- `poc/serve.py`: static server with cross-origin isolation headers (needed only for `threads > 1`).
- Run: `python -m http.server 8765 --bind 127.0.0.1` in the repo root, then open
  `http://127.0.0.1:8765/poc/` (or `python poc/serve.py 8765`, which serves `poc/` at `/`).

## Measured (Chromium-based browser in the Claude desktop app, Windows, 1 thread)
- **About 44 tok/s** on the first page (about 6 s), **slowing with depth**:
  page 1 → 10 of a random document ran at 43.6, 40.6, 32.9, 29.7, 26.8, 24.2, 22.1,
  20.4, 19.0, 17.8 tok/s (page 10 ≈ 14 s). Expect roughly 10 tok/s near the 4,096 cap.

### Slowdown investigation
- **Profile** (KV cache built to a given context, then 20 single-token steps):

  | context | ms/token | KV cache |
  |---|---|---|
  | 16 | 20.7 | 2 MB |
  | 512 | 27.1 | 25 MB |
  | 1,024 | 34.0 | 48 MB |
  | 2,048 | 51.8 | 95 MB |
  | 3,072 | 71.3 | 142 MB |

  ≈ 20.5 ms + 16.5 µs per context token. Essentially all of it is inside the
  model call; our overhead (`getPastKeyValues`, attention mask) is < 0.05 ms.
- **Cause:** mostly **copying the KV cache**. Each step ONNX Runtime Web copies
  the whole cache from JS into WASM memory, the attention op concatenates
  past + new into a fresh tensor, and the result is copied back out to JS. A
  142 MB copy measured 14–18 ms in this browser, so three of them account for
  most of the +50 ms at 3,072. The rest is attention arithmetic. ORT Web's WASM
  backend has no way to keep outputs inside WASM memory between runs
  (`preferredOutputLocation` only covers GPU/WebNN).
- **Multithreading** (`serve.py` adds the COOP/COEP headers that WASM threads
  need; `bench.html?threads=N`): **deterministic**, with the same fingerprints at 256, 512,
  768 and 1,024 tokens for 1 and 4 threads, but **no real gain**: 48.6 vs 43.7 tok/s on
  the first page and 29.7 vs 30.0 by token 1,024. Single-token matrix-vector work
  is too small to split well, and threads don't touch the copies.
- **fp16 KV cache** (`q4f16` variant, half the bytes to copy; also a different
  model, so a new library): unusable. It hadn't finished 256 tokens after 2½
  minutes (q8: 6 s), likely because the WASM CPU backend has no native fp16
  arithmetic and converts back and forth.
- **Not available here:** a recurrent model with a fixed-size state (RWKV,
  Mamba), which Transformers.js 3.8 doesn't run; and a sliding window, which would
  need a full one-token-per-call re-read of the window at each slide.
- **What's left:** lower the cap (2,048 → worst ~52 ms/token, ~19 tok/s), and/or
  hide the latency by writing the next page in the background while the current
  one is being read (a page takes longer to read than to write until roughly page 10).
- Random documents rarely end on their own: one ran 2,560 tokens (13,842 bits)
  with no end-of-text. Temperature-1 samples from a small model drift into
  high-entropy text and seldom produce EOS.
- Self-test sentence (121 chars): 160 bits, 33-character address, fingerprint `b04b7094`.
- `Hello world`: 39 bits, 8 characters. `the the …` (8×): 83 bits. A random
  17-character string: 156 bits.
- A random 256-token page: 747–2,370 bits over eight samples (≈150–475 characters).
- All tested texts round-trip exactly (empty text, Unicode/CJK/emoji/tabs, code, gibberish).
- A 3-page document: a 540-token text (two pages of `g` + Japanese + emoji) found at a
  599-character address (2,995 bits for a 2,993.4-bit cost). It opens as pages of
  256 / 256 / 28 tokens; page 3 is marked as the end, and the pages join back to
  exactly the original text, with no broken characters.

## Visual direction

The full spec and the reusable code are in `design/` (start with `design/UI.md`). In short:

- **The look:** a phosphor CRT terminal in the style of an 80s library catalogue terminal: Babel's
  "high tech", but still retro, counterpart. Phosphor colour, font and effects stay changeable
  (amber, VT323, glow + scanlines + curved screen + surprisal shading by default).
- **No typing commands:** function keys (F1–F4, arrows, Esc) that are also buttons. Typed shell
  (layout A) was rejected. A split-pane workstation (layout C) wasn't chosen, but its live panel may
  come back in the right-hand band.
- **Surprisal shading:** a token's brightness follows its cost in bits, so the library's idea shows
  on the page.
- **Page layout:** a 4:3 monitor fitted to the window height, bands on both sides for extra content;
  the bands stack under the monitor when narrow; on phones the screen fills the viewport and the
  keys become a touch bar.
- **The screen:** a 26-row grid sized from the screen height, text at most 84 columns, an address
  box that wraps onto up to 3 lines.
- **Reuse:** `design/crt.css` and `design/crt-layout.js` are meant to be used by the app as they
  are; `design/reference.html` shows every state to match.

Round 1 of the exploration (three layouts, the first layout mock) is at git tag `design-round-1`.

## Next: the engine for the real project

The POC's engine (Transformers.js → ONNX Runtime Web) is not what the real project
should use. The main reason is not speed but ownership of the numerics: the engine's
exact floating-point behaviour *is* the library. A different engine version, kernel or
reduction order gives different logits and re-addresses every document.

What the POC taught us:
- **Determinism belongs to the engine, not to JS.** We already needed one token per call
  (q8 dynamic quantization) and a custom `dexp`. Any ONNX Runtime upgrade can change kernels.
- **Plain WASM float maths is deterministic across machines:** IEEE-754, round-to-nearest,
  no automatic FMA, fixed SIMD128 semantics. What breaks it is relaxed SIMD
  (`relaxed_madd`, `relaxed_dot`), multithreaded reductions, and libraries that choose
  code paths per CPU. An engine we own can avoid all three.
- **The deep-page slowdown is the off-the-shelf design** (whole KV cache copied JS↔WASM
  and concatenated every token, see Slowdown investigation). An engine that keeps the KV
  cache in WASM memory and appends in place only pays for reading it during attention.
- **The coding layer is cheap** (well under 1 ms per token in JS); moving it into WASM is
  about a single source of truth, not speed.

### First choice: our own engine (Rust → WASM)

A custom forward pass for the Llama architecture (SmolLM2 is plain Llama: RMSNorm, RoPE,
grouped-query attention, SwiGLU), with the quantization, arithmetic coder and tokenizer
in the same module and a thin JS layer for the UI. Karpathy's `llama2.c` (`runq.c`, int8)
shows the scale: roughly 1,000 lines of C; we expect 1–2k lines of Rust.

- **Determinism by construction:** we fix the order of every operation, including `exp`
  and softmax. The edition becomes "this source at this commit", not a pinned binary of
  someone else's.
- **Native build for free:** the same code compiled natively gives identical bits, so a
  CLI/server for test vectors, bulk encoding and indexing.
- **Threads become safe:** split matrix multiplies by output row, so each dot product is
  still done by one thread in a fixed order. Results are identical for any thread count.
- **Deliberate numerics:** ggml's standard quantization throughout: a standard GGUF (Q8_0 or
  Q4_0 weights), activations quantized per row to Q8_0 blocks (per token, so independent of
  batch shape), Q8_0 KV cache. Integer dot products make cross-platform exactness nearly
  trivial to argue. (Details: ROADMAP.md, phases 0.5 and 2.)
- **Tokenizer is part of the edition.** Decoding is concatenating bytes; encoding needs BPE
  plus the pre-tokenizer regex (a few hundred lines), covered by the native test vectors.
- **Speed estimate:** reading 135 MB of int8 weights per token bounds one thread at roughly
  10–15 ms/token, about what ONNX Runtime does at the start. The gains are staying flat with
  depth, and threads.

**Spike before committing:**
1. Port a `runq.c`-style forward pass for SmolLM2 to Rust, reading a standard GGUF (Q8_0 or Q4_0).
2. Check the logits are close to ONNX (close only: it is a new edition), and that the native
   build and the WASM build in Chrome and Firefox are bit-identical.
3. Measure ms/token at context 16 / 1024 / 4096, on 1 and 4 threads, against the POC numbers.

### Second choice: llama.cpp / ggml built to WASM

Our own build (or wllama), GGUF Q8_0, coding in JS. Same KV-cache benefit (stays in WASM
memory; attention only reads it). Needs a small C binding to return the full logits every
token. Determinism is good if pinned to one self-hosted binary on 1 thread, but we would be
pinning someone else's code paths rather than owning them. Fallback if the spike shows a
speed or effort problem.

### Also considered
- **ONNX Runtime Web directly** (without Transformers.js): least work, but keeps the KV-cache
  copy and leaves determinism to their kernels.
- **candle (Rust) to WASM:** in-WASM KV cache and pinnable, but its matrix-multiply library
  picks kernels by itself.
- **WebGPU engines** (WebLLM, Transformers.js on WebGPU): ruled out for the mapping, since GPU
  float results vary between vendors and drivers.

## Next: stack and hosting for the real project

### Hosting: Cloudflare
- **Workers with static assets** (not Pages, which Cloudflare is folding into Workers): one
  `wrangler` config for the app files, an R2 binding and the response headers.
- **Weights in R2, not static assets.** Static assets are capped at 25 MiB per file; the
  weights are about 140 MB. R2 has free egress, which matters when every visitor downloads them.
- **Served by the Worker on the same origin** (`/w/…` reads R2). With COOP/COEP on (needed for
  WASM threads), a cross-origin weights URL would also need CORP/CORS headers; same origin avoids
  that. The Worker sets `Cache-Control: immutable`, supports range requests and sends
  `Content-Length`, so the boot meter shows real progress.
- **Editions live in R2, apart from app deploys.** Each edition's weights *and* engine `.wasm` sit
  under immutable, hash-named keys (`editions/v1/<sha256>.bin`). An app deploy can't change an
  edition. Links carry the edition: while it's still supported, the app serves it with its own
  engine and weights; if not, the address opens in the current edition with a warning. Old editions might be kept, but no promises
  (a toy first and foremost).
- **Don't trust the bytes in transit.** Compression is fine; Rocket Loader and similar
  optimisations stay off. The client checks the weights' hash after download.
- **COOP/COEP on every response from day one**, R2-served files included. Easy to set from the
  start, awkward to add later, even if the spike shows threads aren't worth it.

### Front end: TypeScript, Vite, no framework
- **Vite** for TypeScript, module Web Workers, `.wasm` and hashed filenames. Its dev server sends
  COOP/COEP and replaces `serve.py`; `wrangler dev` for a production-like check.
- **No UI framework.** A fixed grid with about ten states: plain TS modules and a small state
  machine, reusing `crt.css` and `crt-layout.js` (ported to TS).
- **No numerics in TypeScript.** Coder, `exp`, quantization and tokenizer all live in the Rust
  engine, so the TS build (esbuild) can't affect any address.
- **Rust → WASM via `wasm-bindgen`**, with a deliberately thin API: open, step, encode,
  fingerprint. The Rust build runs before Vite.
- **One repo, two toolchains:** a Cargo workspace (`engine/`) and a root `package.json`
  (`app/`); one script builds the WASM, then the app.
- **Tests:** Vitest for TS logic (paging, URL state, state machine); Playwright for the
  cross-browser fingerprint check.

## Known limitations and open questions
- **Not yet verified across browsers.** Firefox and Safari fingerprints are still untested.
- **Non-canonical tokenizations:** the same text can be reached through
  different token splits, so it appears at several addresses. Search returns the
  standard split's address, which may not be the shortest overall.
- **Address position quirk:** EOS is token 0, so it owns the bottom of every
  interval. The empty address decodes to the empty page, which costs 24 bits by
  probability but has a 0-character address.
- Documents are capped at 4,096 tokens. Going beyond would need a sliding context
  window, and re-reading the window must also go one token per call (batched
  prefill changes the logits, see Determinism), which would cost time at every slide.
- Borges-style hall/shelf/volume formatting of addresses: decided against; addresses stay
  base32 after a fixed `0.`.

## Explored and rejected

All of the following was built and measured. The code is preserved in git at tag
**`experiments-snapshot`** (`git checkout experiments-snapshot`).

### Page ordering (First / Prev / Next)
- Addresses were ordered **shortlex** over canonical bitstrings (no trailing zero
  bits): a bijection with the natural numbers, shown as a page №. № 0 is `""`,
  and № `2^(n−1)+j` is the n-bit address `2j+1`, i.e. the points 0, ½, ¼, ¾, ⅛, …
  There's a first page and no last. Next/Prev skipped addresses that were only
  longer duplicates of an earlier page.
- **Finding:** page order ≠ likelihood order. Position 1 (`g` = ½) holds a page
  costing 1,610 bits, and positions 1–23 cost 1,100–2,500 bits, the same range as
  random pages. Once an address's bits are used up, the point's relative position
  in the shrinking interval evolves like a pseudo-random number, so the rest of
  the page is a temperature-1 sample. Only the exact point 0 stays at the bottom.
- **Rejected because** neighbouring long addresses differ only in the last token
  or two, and neighbouring short ones are unrelated samples.

### Interval addressing (`?mode=interval`)
- The address was read as the dyadic interval `[v/2ⁿ, (v+1)/2ⁿ)`, written as the
  point address of its midpoint (so the same strings worked). A page held only the
  tokens the **whole interval** agrees on, so its cost could never exceed the address length.
- Measured: round-trips exact, and addresses only a few bits over the cost
  (`Hello world` 39.4 → 45 bits). But the order starts with fragments: only 5 of
  the first 40 positions were new pages (the empty page, then single first tokens
  like " pulumi", " noqa", "firehose"), the rest duplicates. A full 256-token
  page needs 800+ address bits.
- **Rejected because** it trades full pages for an honest ordering, and the
  ordering itself was dropped.

### Probability-sorted layout (`?order=rank`)
- Sub-intervals sorted by descending frequency (ties by id), so the bottom of
  every interval is the most likely token. Deterministic via a unique integer sort
  key; cost ~3 ms per step (39 vs 44 tok/s).
- Measured: address `""` became the **greedy page** (256 tokens for 127.6 bits,
  repetitive as predicted). Every other point address was unchanged in character
  (still a random sample, 561–2,706 bits). In interval mode, likelier branches came first.
- A greedy tail would need an explicit rule: once the address stops deciding
  tokens, continue greedily. Not built.
- **Rejected because** without an ordering it only changes one address.

### Other codes considered (not built)
- **Huffman** (rebuilt each step, codes assigned most likely first) has the same
  likely-first property, but whole-bit codeword lengths add an estimated 10–25%
  to address length on LM text (a 98% token still costs 1 bit). Its only gain is
  exact codeword boundaries, i.e. fewer interval-mode duplicates.
- **Rank + Elias-gamma** ignores the actual probabilities (a 40% and a 99% top
  token both cost 1 bit), but browsers only need to agree on the *ranking*, not
  exact probabilities. Worth revisiting if cross-browser determinism proves fragile.
- **Exact likelihood order** (№ k = k-th most likely page) has no random access:
  you'd have to rank everything before page № k.
