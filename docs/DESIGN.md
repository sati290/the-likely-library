# The Likely Library: design

How the library works and why: the mapping, the coder and what makes an edition. The rest of the
design is split by topic, so read only the file the work touches:

| File | Covers |
|---|---|
| [DESIGN-MODEL.md](DESIGN-MODEL.md) | The model, tokenizer, weights and quantization, and how GGUFs are built |
| [DESIGN-ENGINE.md](DESIGN-ENGINE.md) | Engine decisions (why our own, its API and worker) and the memory budget; how it computes is in [ENGINE.md](ENGINE.md) |
| [DESIGN-APP.md](DESIGN-APP.md) | The screen, pages and navigation, rolling context, stack and hosting |
| [DESIGN-POC.md](DESIGN-POC.md) | The proof of concept: what it taught, its baseline, what it ruled out |

The plan (phases, open questions, measurements still to make) is in [ROADMAP.md](ROADMAP.md); the
engine's internals (kernels, operation order, layouts) in [ENGINE.md](ENGINE.md); the screen and
every state in [design/UI.md](design/UI.md).

## The idea

A library of every possible text, browsable by address, in the spirit of Borges' *Library of
Babel*, with one change: address length follows a language model's probabilities. Likely text sits
at short addresses and noise is pushed out to very long ones.

The mechanism is arithmetic coding driven by a language model:

- **Address → document (decoding):** read the address as a bitstream and run the arithmetic
  *decoder*, using the model's next-token distribution at each step.
- **Text → address (find):** run the arithmetic *encoder* on the text; the address is the
  shortest bitstring that decodes back to it.
- **A text's shortest address ≈ −log₂ P(text) bits,** i.e. how surprising the model finds it.

What follows from that:

- **Random addresses read like plausible text, not noise.** Decoding random bits is sampling from
  the model at temperature 1. Gibberish exists, but only at long addresses.
- **The guarantee runs one way.** Every *text* gets an address about as long as its cost. A short
  *address*, however, is not a likely page: once its few bits are used up, the rest is an ordinary
  random sample seeded by the address.
- **The most likely texts are dull and repetitive.** The single most probable sequence is not a
  *typical* one: a loop pays a few bits to start and is then nearly free, while fluent text pays a
  steady few bits per token. Fluent text dominates because there is so much of it, not because
  any one page is likely.
- **Random documents often end on their own, but not always:** in Phase 0.5 most ended before
  the 4,096-token cap and the rest ran to it ([MODEL-CHOICE.md](MODEL-CHOICE.md)). So the
  end-of-text page is a common sight, and so is the cap. After launch, rolling context lets the ones that don't end run on.
  - **Rejected expectation:** that they rarely end and most run to the cap. It came from the POC,
    whose one long sample ran 2,560 tokens without end-of-text.
- **Random pages cost far more than ordinary text,** about twice as much per token
  (MODEL-CHOICE.md): temperature-1 samples drift into high-entropy text (names, lists, code,
  other scripts), and that costs what it is.

## Mapping

- **Address:** a base32 string (`0-9a-v`, 5 bits per character), read as the binary fraction
  `0.<bits>` followed by **implicit trailing zeros**. Any string in the alphabet is a valid
  address, and appending `0`s never changes the document. The screen shows it after a fixed `0.`
  (a point in [0, 1)). No Borges-style hall/shelf/volume formatting.
- **Document:** decoding starts from token 0 (`<|endoftext|>`, also the BOS) and runs until the
  model emits end-of-text or the **token cap of 4,096** is reached (after launch, rolling context lifts
  the cap: DESIGN-APP.md, *Rolling context*).
- **Find** appends end-of-text (unless the text reaches the cap), and encodes
  the **standard
  tokenization**. The same text can also be reached through other token splits, so it has
  several addresses; the standard split's may not be the shortest. Accepted for v1.
- **Shortest address:** once a document has ended, the decoder's final interval gives its
  shortest address for free; the end-of-text page shows it.
- **Every address has a document and every text (up to the cap) has an address.** Not
  one-to-one: many addresses share a document, as in the original. The exception is a text that
  holds a byte no token has (DESIGN-MODEL.md, *Tokenizer*): no document holds it, and find
  gives the address of the text without those bytes.
- **Layout:** sub-intervals in **token-id order**. There is no ordering of addresses to browse
  (no first page, no "next address"): see the rejected experiments in [DESIGN-POC.md](DESIGN-POC.md).
- **Quirk:** end-of-text is token 0, so it owns the bottom of every interval. The empty address
  decodes to the empty document, which costs 24 bits by probability but has a 0-character
  address.
- **Random document:** 2,048 random bits (`crypto.getRandomValues`), so a 410-character address.
  Past those bits the implicit zeros take over and the rest reads the same.

## Coder

An arithmetic coder over exact integers, driven by the model's logits, in the Rust engine. It
must be **consistent with itself on every platform**: the edition's test vectors define it, not
the POC. It keeps **the POC's algorithm and constants** (`poc/coder.js`, `poc/library.js`) anyway,
since nothing in them is slow or worth changing, so `coder.js` serves as an independent test
oracle for the port. The procedure and its constants are in [ENGINE.md](ENGINE.md), *Coder*. What
it guarantees, and why:

- **Our own `exp`, in f64,** from `+ − × ÷` and rounding only, since `Math.exp` may differ
  between browsers (DESIGN-POC.md) and libm between platforms.
- **Every token gets a frequency of at least 1,** so every sequence is reachable, with totals of
  up to 2²⁴: the floor reserves V / 2²⁴ ≈ 0.3% of the space (16-bit totals would give ~75% of it
  to the floor with a 49k vocabulary).
- **Exact intervals** in arbitrary-precision integers: nothing is truncated except one division,
  done identically on both sides. The last symbol takes the remainder, so the sub-intervals tile
  the interval and **every point decodes**.
- **Fingerprint:** a 32-bit hash over every frequency table used, in order. Same fingerprint =
  same library; it is the cross-platform check and the self-test.
- **Rejected: matching `coder.js` as a requirement.** POC addresses don't open the same documents
  anyway (another model, per-batch activation quantization), so compatibility preserves no
  library; it only gives a test oracle. If the coder ever needs to differ before `v1`, it may,
  and the change is recorded here. Nothing pushes it yet: per token the coder costs about 1M
  flops (49k `exp`s) against about 270M for the forward pass.
- **Changed from the POC: the shortest address in one step.** It is the arithmetic coder's usual
  final output, the point with the fewest bits in the final interval: the bits both bounds
  share, then a 1 (ENGINE.md, *Coder*). The coder keeps the interval exact rather than emitting
  bits as they settle, so it picks this once, after the last token. `coder.js` finds the same
  point by trying every length in turn, quadratic in the interval's bits (tens of kilobits at the
  cap). Rejected on the way: a binary search on the length, the same result in about 17 steps
  of that cost, where the direct formula needs one.
- **Not needed: a fixed-width coder** (a 64-bit window with carry propagation instead of
  arbitrary-precision `low`). It gives the same intervals without a bigint crate, but is more
  intricate, and the bigint's cost is negligible: `low` grows to tens of kilobits at the
  4,096-token cap (random pages cost up to about 9 bits per token, so about 38k bits; at most
  24 bits per token, so about 98k bits).

## Determinism and editions

The engine's exact arithmetic *is* the library: a different kernel, reduction order or library
version gives different logits and re-addresses every document. So the numerics are ours, end to
end, in one Rust engine.

- **Plain WASM float maths is deterministic across machines** (IEEE-754, round-to-nearest, fixed
  SIMD128 semantics; only NaN bit patterns may vary, and none reach the coder). The engine avoids what breaks it: FMA contraction, relaxed SIMD
  (`relaxed_madd`, `relaxed_dot`), reductions split across threads, and libraries that pick code
  paths per CPU.
- **Fixed operation order everywhere,** including softmax, RMSNorm and every dot product (the
  order itself: ENGINE.md). Our own `exp`, `sin` and `cos`: no libm on the coding path.
- **Threads are safe** only one way: split matrix multiplies by output row, so each dot product is
  still done by one thread in a fixed order. Results are then identical for any thread count.
- **Batching is safe by construction,** so find runs batched. Nothing in the forward pass mixes
  tokens except attention: activations are quantized per row (DESIGN-MODEL.md), and RMSNorm,
  RoPE, SwiGLU and every dot product work on one token. A batched matrix multiply only reuses
  each weight row across the batch's tokens, with each dot product still `dot_row`'s
  (ENGINE.md), in its order. Attention stores the batch's K and V in the cache first, then token
  i reads positions 0..=i, the same quantized bytes a one-token step reads. A test checks batched
  logits against one-token steps, bit for bit (the POC's per-batch quantization had made this
  impossible).
- **No numerics in TypeScript.** Coder, `exp`, quantization and tokenizer all live in the engine,
  so the TS toolchain can't affect any address.
- **The tokenizer only decides which address find returns.** Decoding never tokenizes: it turns
  each token id into that token's bytes. A tokenizer change after the freeze changes find's
  results, but never what a shared address opens.
- **Checked by fingerprints:** native, WASM outside a browser, and Chrome, Firefox and Safari must
  produce the same fingerprints (Playwright's WebKit helps but isn't Safari).

**An edition** is everything that defines the library: model and weights (GGUF hash, which covers
the tokenizer), engine commit (every kernel's operation order, `exp`), coder constants, token cap
(with rolling context, also the window rule: W and the sink). Page size is not part of it.

- **Frozen when its first address is shared.** UI can change forever; engine changes after the
  freeze mean a new edition. No address is stable before `v1`.
- **Links carry the edition:** `#e=v1&a=<address>`. A
  supported edition is served with
  its own engine and weights. An unsupported one opens the address in the current edition with a
  warning that the page differs from what was shared, and the URL switches to the current
  edition, so sharing it again is consistent.
- **Old editions might be kept, no promises.** A toy first and foremost.
- **Editions live apart from app deploys:** each edition's GGUF and engine `.wasm` sit in R2 under
  immutable, hash-named keys (`editions/v1/<sha256>.bin`); an app deploy can't change them. An
  old edition's engine is served for as long as the app still speaks its worker protocol.
- **Don't trust the bytes in transit:** the client checks the weights' hash after download.
