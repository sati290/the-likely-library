# The Likely Library: POC design notes

## Goal

A library of every possible text, browsable by address, in the spirit of Borges'
*Library of Babel*, with one change: addresses are ordered by a language model's
probabilities. Likely text sits at short addresses and noise is pushed out to
very long ones.

The mechanism is arithmetic coding driven by an LLM:

- **Address → page:** read the address as a bitstream and run the arithmetic
  *decoder*, using the model's next-token distribution at each step.
- **Text → address ("search"):** run the arithmetic *encoder* on the text; the
  address is the shortest bitstring that decodes back to it.
- **Address length ≈ −log₂ P(text)**, i.e. how surprising the model finds the text.

This is a throwaway proof of concept: version A, fixed-length pages.

## Expected behaviour (and why)

- **Random addresses read like plausible text, not noise.** Decoding random bits
  is the same as sampling from the model at temperature 1. Gibberish exists, but
  only at long addresses.
- **The shortest addresses hold dull, repetitive text.** The single most probable
  sequence is not a *typical* one. A loop pays a few bits to start and is then
  nearly free, while fluent text pays a steady few bits per token. Fluent text
  dominates as a category because there is so much of it, not because any one
  page is likely. Models over-predicting repetition strengthens the effect but
  doesn't cause it.

## Decisions

### Mapping (version A: fixed-length pages)
- An address is a base32 string (`0-9a-v`, 5 bits per character), read as the
  binary fraction `0.<bits>` followed by **implicit trailing zeros**. Any string
  in the alphabet is a valid address, and appending `0`s never changes the page.
- Decoding runs until the end-of-text token or **256 tokens**, whichever comes
  first. Search appends end-of-text unless the text fills the page exactly.
- Every address has a page and every text (up to 256 tokens) has an address.
  The mapping isn't one-to-one: many addresses share a page, as in the original.
- After decoding, the page shows its **shortest address**, which comes free
  from the decoder's final interval.

### Ordering (first / next / prev)
- Addresses are ordered **shortlex** over *canonical* bitstrings (no trailing
  zero bits): shorter first, then by value. This is a bijection with the natural
  numbers, shown as the **page №**:
  `№ 0 ↔ ""`, and `№ 2^(n−1)+j ↔` the n-bit address with value `2j+1`, i.e. the
  points 0, 1/2, 1/4, 3/4, 1/8, 3/8, … There is a first page and no last.
- A page's position is its **shortest address**. Next/Prev step the number and
  skip an address that is only a longer duplicate of a page reached earlier
  (detected by decoding it and comparing with its shortest address). Opening a
  non-canonical address (e.g. a 2048-bit random one) shows the page and
  navigates from its shortest address.
- `toIndex`/`fromIndex`/`canonical` are in `coder.js`; `neighbour()` is in `library.js`.
- Measured: positions 0–23 are all canonical (no skips). With point semantics a
  duplicate needs a page wider than 2^−n to contain two level-≤n points, which is rare.

### ⚠ Finding: with point semantics, page order ≠ likelihood order
Search keeps its guarantee: a text's shortest address is at most about
−log₂ P + 2 bits. The **converse fails**. A short address is a single point,
and a point can land inside a very improbable page. Position 1 (address `g` =
the point 1/2) holds a 256-token page costing **1,610 bits**. Positions 1–23
mostly cost 1,100–2,500 bits, the same as random pages (measured 747–2,370 over
eight random pages). ~~An earlier version of these notes blamed the trailing zeros
for pushing toward the bottom of each interval.~~ That was wrong. Once the
address's bits are used up, the point's relative position inside the shrinking
interval evolves like a pseudo-random number, so **the rest of the page is an
ordinary temperature-1 sample seeded by the address**. Only the exact point 0
(address `""`) stays at the bottom forever. Sometimes the position lands near
EOS, which ends the page early (pages of 2, 31 and 107 tokens).

So walking the order does not walk pages from likely to unlikely. Options:
1. **Keep point semantics** (as built): every address is a distinct page, but
   the order says nothing about likelihood.
2. **Prefix semantics** (version B): a page is only the tokens its address
   interval fully determines, so page cost ≤ address length. The order then
   starts with tiny fragments, and many neighbouring addresses share a prefix
   (lots of skipping). **Implemented as interval mode, see below.**
3. **True likelihood order**: enumerate complete pages by the largest dyadic
   interval inside each page's interval (address length within ~2 bits of the
   cost). "Next" becomes a branch-and-bound search over the token tree, pruning
   prefixes narrower than 2^−n. Faithful to the goal, but each step may need
   many model calls; realistic only for short pages / small n.

### Two address readings: `?mode=point` (default) and `?mode=interval`
Switchable on the page (radio buttons) and via the query parameter. Switching
re-reads the current address string in the other mode. Both modes share the
same base32 strings.
- **Point:** as above. The address is the point `0.<bits>000…`; the page runs to
  EOS or 256 tokens.
- **Interval:** the address is the dyadic interval `[v/2ⁿ, (v+1)/2ⁿ)`, written as
  the point address of its **midpoint** `(2v+1)/2ⁿ⁺¹`. Every non-empty canonical
  point address is the midpoint of exactly one dyadic interval, so the strings
  stay valid and canonical. `g` (= ½) is the whole interval `[0,1)`; `""` is read
  as `g` too. Interval page № i is point page № i+1, so `[0,1)` is № 0.
- Interval decoding emits a token only when the **whole interval** falls inside
  that token's sub-interval (`target` for the low end, `targetHi` for the last
  point). Otherwise the page stops (`end: 'open'`: the address doesn't decide the
  next token). So **a page's cost never exceeds its address length**.
- Shortest address of a page in interval mode:
  - page ended by EOS or the length limit: the largest dyadic interval inside
    its interval (`largestInside`, within ~2 bits of the cost);
  - page stopped `open`: the shortest dyadic interval inside the prefix's interval
    that straddles a boundary between two next-token sub-intervals
    (`shortestStraddling`, which scans the boundaries level by level).
- Search encodes `text + EOS` and returns `largestInside`, so the found address
  decodes to exactly that complete text.

### Token layout inside the interval: `?order=vocab` (default) and `?order=rank`
Independent of the mode, so there are four combinations; switchable on the page.
- **vocab:** sub-intervals in token-id order (the original layout).
- **rank:** sub-intervals sorted by descending frequency, ties broken by ascending
  id, so the bottom of every interval is the most likely token. Measured effects:
  - point mode: address `""` (№ 0) is now the **greedy page** (identical to
    `generate()` with greedy decoding): 256 tokens for just **127.6 bits**, and
    repetitive as predicted ("The EHD is a health directive that aims to…" ×N);
  - point mode, every other address: **no improvement**. The tail is still a
    pseudo-random sample (pages № 1–15 cost 561–2,706 bits). I predicted a greedy
    tail, which was wrong for the reason given in the Finding above;
  - interval mode: within one address length, lower addresses take likelier
    branches. The first new pages are now № 7 " noqa" (2.5 bits), № 18
    " pulumi" (2.9), № 20 "firehose" (3.0), № 31 " noqa:" (4.0, two tokens).
    Still 5 of the first 40 positions;
  - speed: the per-step sort costs ~3 ms (39 vs 44 tok/s).
- A **greedy tail** would need an explicit rule: once the address stops deciding
  tokens (interval mode's `open`), continue greedily instead of stopping. That
  gives every address a full page that costs about the address length plus a
  cheap greedy tail. Not built yet; working out its shortest address needs care,
  because the same page can be reached by stopping at any point within its
  greedy tail.
- Deterministic: the sort key `(2^24 − f)·2^16 + id` is an exact, unique integer
  below 2^41 in a `Float64Array`, sorted by the typed-array numeric sort.
  Decoding sorts all 49,152 entries each step (`arrange`); encoding needs only the
  cumulative frequency of the chosen token, computed in one pass (`cumIn`).
- Other codes considered and not used:
  - **Huffman** (rebuilt each step, codes assigned most likely first) has the same
    likely-first property, but whole-bit codeword lengths add an estimated 10–25%
    to address length on LM text (a 98% token still costs 1 bit). Its only gain
    is exact codeword boundaries, i.e. fewer interval-mode duplicates.
  - **Rank + Elias-gamma** ignores the actual probabilities (a 40% and a 99% top
    token both cost 1 bit), but browsers only need to agree on the *ranking*, not
    exact probabilities. Keep it in mind if cross-browser determinism proves fragile.
  - **Exact likelihood order** (№ k = k-th most likely page) has no random
    access: you'd have to rank everything before page № k.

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
- `index.html`: UI (open address, random page, first/prev/next with ← → keys,
  find text, self-test).
  The address lives in the URL hash (`#a=…`) so pages can be shared.
- `library.js`: model loading, the one-token stepper, `encode` and `decode`, edition constants.
- `coder.js`: deterministic `exp`, quantization, BigInt arithmetic coder, base32 addresses.
- Run: `python -m http.server 8765` in this folder, then open `http://127.0.0.1:8765/`.

## Measured (Chromium-based browser in the Claude desktop app, Windows, 1 thread)
- **About 44 tok/s**: a full 256-token page in about 6 s.
- Self-test sentence (121 chars): 160 bits, 33-character address, fingerprint `b04b7094`.
- `Hello world`: 39 bits, 8 characters. `the the …` (8×): 83 bits. A random
  17-character string: 156 bits. A random 256-token page: 747–2,370 bits over eight samples (≈150–475 characters).
- All tested texts round-trip exactly (empty text, Unicode/CJK/emoji/tabs, code, gibberish).
- **Interval mode:** all round-trips pass, and the address is only a few bits over
  the cost: empty text 24 → 25 bits, `Hello world` 39.4 → 45, a 57-character sentence
  89.1 → 95, gibberish 156.2 → 160 (rounded up to whole 5-bit characters). A random
  2048-bit interval gives a full page costing 1,602.3 bits whose shortest address is 1,605 bits.
- **Interval ordering:** only 5 of the first 40 positions are new pages. № 0 is the
  empty page, then the most likely first tokens: № 19 " pulumi" (2.9 bits),
  № 22 " noqa" (2.5), № 28 "firehose" (3.0), № 32 "Upvotes" (4.0). The rest are
  duplicates, mostly of the empty page, and skipping them is cheap (all 40
  decoded in 0.9 s). Expect early pages to stay short fragments for a long way:
  a 256-token page needs roughly 800+ address bits.

## Known limitations and open questions
- **Not yet verified across browsers.** Firefox and Safari fingerprints are still untested.
- **Non-canonical tokenizations:** the same text can be reached through
  different token splits, so it appears at several addresses. Search returns the
  standard split's address, which may not be the shortest overall.
- **Address position quirk:** EOS is token 0, so it owns the bottom of every
  interval. The empty address decodes to the empty page, which costs 24 bits by
  probability but has a 0-character address.
- Multithreading (needs cross-origin isolation headers) could roughly double
  speed if it keeps logits bit-identical. Not tested.
- Next steps from the discussion: version B (addresses that extend into
  continuations), Borges-style hall/shelf/volume formatting of addresses, longer pages.
