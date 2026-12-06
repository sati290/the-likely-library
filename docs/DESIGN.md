# The Likely Library: design

How the library works and why: the reference for the implementation. The plan (phases, open
questions, measurements still to make) is in [ROADMAP.md](ROADMAP.md); the screen and every state
are in [design/UI.md](design/UI.md); the engine's internals (kernels, operation order, layouts) in
[ENGINE.md](ENGINE.md). The proof of concept that settled most of this is in `poc/`;
what it measured and what it ruled out is at the end ([The POC](#the-poc)).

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
  the cap: see below).
- **Find** appends end-of-text (unless the text reaches the cap), and encodes
  the **standard
  tokenization**. The same text can also be reached through other token splits, so it has
  several addresses; the standard split's may not be the shortest. Accepted for v1.
- **Shortest address:** once a document has ended, the decoder's final interval gives its
  shortest address for free; the end-of-text page shows it.
- **Every address has a document and every text (up to the cap) has an address.** Not
  one-to-one: many addresses share a document, as in the original. The exception is a text that
  holds a byte no token has (*Model and weights*, *Tokenizer*): no document holds it, and find
  gives the address of the text without those bytes.
- **Layout:** sub-intervals in **token-id order**. There is no ordering of addresses to browse
  (no first page, no "next address"): see the rejected experiments at the end.
- **Quirk:** end-of-text is token 0, so it owns the bottom of every interval. The empty address
  decodes to the empty document, which costs about 14 bits by probability (135M) but has a 0-character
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
  between browsers (The POC) and libm between platforms.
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
  tokens except attention: activations are quantized per row (see Model and weights), and RMSNorm,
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
  immutable, hash-named keys (`v1/<sha256>.gguf`); an app deploy can't change them. An
  old edition's engine is served for as long as the app still speaks its worker protocol.
  Immutable is enforced, not only a convention: an indefinite R2 bucket lock on the whole
  bucket stops any object in it being overwritten or deleted. Hash-named keys mean a correct upload
  never overwrites. The cost: the dev edition's GGUFs stay forever too, one per rebuild that
  changes a hash, which is rare and cheap at R2's storage price.
- **Don't trust the bytes in transit:** the client checks the weights' hash after download.

## Model and weights

- **SmolLM2 base** (not instruct: the library should hold general text, not assistant replies).
  English-only is accepted.
- **Chosen in Phase 0.5: SmolLM2-135M, Q8_0, context 4,096.** The measurements and their
  reading are in [MODEL-CHOICE.md](MODEL-CHOICE.md). Why:
  - **Size first:** this is a toy, and 135M Q8_0 fits a 145 MB download and the 200 MB memory
    budget (see Memory).
  - **Q8_0:** as good as f32, where Q5_0 and Q4_0 lose measurably for little memory saved.
  - **One weight kernel** (the tied embedding is Q8_0 in every file), and the fastest candidate.
  - **Context 4,096:** shorter costs noticeably more per token; 8,192 (the trained context) would
    gain little for twice the KV cache.
  - **Rejected: 360M** (at Q8_0, Q5_0 or Q4_0, and at a shorter context). About 10% fewer bits
    per token, so shorter addresses, but about twice the download and memory: not worth it for a
    toy. It stays possible as a later edition.
  - **Rejected: Q5_0 and Q4_0 for 135M:** a small saving in size for a measurable loss, and a
    second kernel. Q5_0 wasn't in the plan: it joined once Q4_0 turned out that costly.

  Both are plain Llama (RMSNorm, RoPE, grouped-query attention, SwiGLU), vocab 49,152, trained
  context 8,192, input embedding tied to the output layer, head dim 64. 135M: 30 layers of width
  576, 9 heads / 3 KV heads; 360M: 32 layers of width 960, 15 / 5. 135M's full shape is in
  ENGINE.md, *Model shape*.
- **Tokenizer:** byte-level BPE (`gpt2` model, `smollm` pre-tokenizer), our own code in the
  engine (ENGINE.md, *Tokenizer*). Vocab and merges are read from the GGUF metadata: one file,
  one hash for weights and tokenizer. Token 0 is both BOS and EOS. HF `tokenizers` is the
  reference.
  - **Not every byte has a token.** SmolLM2's vocabulary lacks 21 byte values:
    - 0xc0, 0xc1 and 0xf5–0xff, which UTF-8 never uses;
    - 0xf1 and 0xf2, which start U+40000–U+BFFFF (planes 4–11, all unassigned);
    - six C0 controls: U+0004, U+0006, U+0013, U+0014, U+0016 and U+001D.

    No token holds them, so no document does either. Find drops them, as HF `tokenizers` and
    llama.cpp do: they aren't an interesting part of any text, and find then works on every
    input.
  - **Rejected: refusing such a text** and pointing at the first such character. It kept find
    exact, but made the worker protocol and the app carry an error for characters nobody types
    on purpose.
  - **Unicode tables:** the version the reference has, 16.0.0, so that find splits text as HF
    does (the 13 code points where even that differs: ENGINE.md, *Tokenizer*).
    - **Rejected: the latest Unicode (18.0.0).** It disagrees with HF on 17,467 code points
      (letters and numbers assigned since 16.0), so for those characters find would split text
      differently from the reference and no reference vectors could check them.
- **Weights: a standard GGUF with standard ggml types** (Q8_0, Q5_0 or Q4_0: int8, int5 or int4 in
  blocks of 32 with an fp16 scale). Either a published file pinned to its repo commit, or one made once with
  llama.cpp's converter and quantizer at a pinned version. No format or quantizer of our own: so
  llama.cpp can run our exact weights as a cross-check, the fallback engine loads the same file,
  and standard tools can inspect it.
  - Q5_0 and Q4_0 files keep the tied embedding at Q8_0, so the engine needs Q8_0 kernels in any
    case.
  - Edition 1 is Q8_0 throughout, weights and KV cache: neither costs measurably against f32
    and f16 (MODEL-CHOICE.md).
  - **K-quants don't help here** (checked in Phase 0.5): they need rows that are a multiple of
    256 values, and SmolLM2's hidden sizes (576, 960) aren't, so llama.cpp falls back to older
    types for most tensors. Our own Q4_K_M build from the F32 GGUF (same recipe) has 166 of 272
    tensors in Q5_0 for 135M (176 of 290 for 360M); K-types only on `ffn_down`, whose rows are
    1,536 or 2,560 wide. So it is in effect a Q5_0 file (105 MB for 135M, 271 MB for 360M) that
    would need five kernels (Q4_K, Q5_0, Q6_K, Q8_0 and f32), and it isn't a candidate.
  - A later edition can use another ggml type without restructuring: GGUF tensor types name the
    format. One engine build only implements its own edition's types.
- **Quantization scheme: ggml's, throughout:** activations are quantized to Q8_0 per row before each
  matrix multiply, as ggml does on CPU, so llama.cpp measures what the engine does and batch shape
  doesn't change the logits (Determinism and editions). KV cache in Q8_0. An
  F32 path exists natively, for checks only. The kernels: ENGINE.md.
  - **Rejected: llama.cpp's KV rotation.** From the `v1.1.1` we pin, llama.cpp multiplies Q, K
    and V by a 64 × 64 Hadamard matrix before a quantized KV cache (and the attention output
    back), to spread outliers before rounding; it was on in Phase 0.5's Q8_0-KV measurements.
    For SmolLM2-135M it changes nothing that matters: over 4 chunks per slice, with vs without,
    +0.0003 (wiki), +0.0015 (fiction), −0.0017 (code) bits/token. Not worth four 64 × 64
    multiplies per head per layer and a step outside ggml's plain scheme.
- **Every GGUF is made by us,** from HuggingFaceTB's base safetensors at a pinned commit, with
  llama.cpp at a pinned release: `convert_hf_to_gguf.py --outtype f32` (lossless from bf16, and
  the native F32 path's file), then `llama-quantize` with the token embedding and output pinned to
  Q8_0. Same recipe for every candidate, so they differ only in model and type. The build is
  reproducible (same SHA-256 on a rebuild), and our 135M Q8_0's tensors are byte-identical to
  ggml-org's file.
  - **The converter's metadata is pinned in the record** (`--metadata`): `general.name`,
    `basename` and `size_label` per source, and the other fields it would guess from the source
    directory's name (organization, finetune, version) cleared. Found when a cache directory
    named `smollm2-135m@93efa2f` put `general.finetune = "135m@93efa2f"` into the file. Rebuilt
    from that same directory with the metadata pinned, every GGUF matches its earlier hash.
  - **Rejected: naming the source directory after the repo** (`SmolLM2-135M`) to steer the
    guess. It worked, but made the cache layout part of the GGUF's hash.
  - **Downloads use `huggingface_hub` with Xet, at a fixed 8 connections**
    (`HF_XET_FIXED_DOWNLOAD_CONCURRENCY`), telemetry off. Hugging Face's CDN sometimes throttled a
    single connection to ~35 KB/s, and Xet's adaptive concurrency then backed off to one
    connection (~34 KB/s); at a fixed 8 it held ~0.8 MB/s.
  - **Rejected: our own parallel range downloader** (8 MB chunks over 8 connections, resumable).
    It got up to ~7 MB/s once, but timings varied too much between runs to show it beats Xet, and
    an off-the-shelf client is less code to keep. Eight fixed ranges, before that, stalled on one
    slow connection.
  - **Rejected: caching file hashes** by size and modification time. It made an up-to-date build
    0.3 s instead of 1.9 s (2.7 GB of GGUFs, warm OS cache), not worth a state file and trusting
    timestamps over bytes.
  - **Rejected: published GGUFs as the source.** ggml-org's covers only 135M; the third-party
    360M files have sloppy metadata or no Q4_0, and a third party's file pins their recipe, not
    ours. ggml-org's 135M Q8_0 (made from the same commit) is kept as a cross-check only.
- **Weights are not in git** (90–400 MB per edition). The repo holds the **edition record**
  (`editions/<edition>.toml`): sources (repo, commit, SHA-256 per file), llama.cpp tag and commit,
  the commands, and each GGUF's SHA-256. One lazy command, `tools/weights.py build`, does the rest
  in the git-ignored `.cache/`. It always syncs the tools' Python environment first (a uv project
  in `tools/`, locked in `uv.lock`; quick when in sync), then, only for GGUFs that are missing or
  don't match their hash: llama.cpp at the pinned commit, the compiled tools, the sources, the
  GGUFs, every hash checked. From the R2 upload (ROADMAP.md, Phase 2), public R2 holds the
  canonical GGUF, with the model's license next to it, and a private R2 archive keeps the source
  safetensors.
  - **Rejected: an unlocked venv** (`uv pip install` of llama.cpp's own requirements file into
    `.cache/venv`). That file pins torch and transformers but leaves numpy, sentencepiece,
    protobuf, CMake and Ninja as ranges, so two machines could get different packages (only the
    GGUF hashes would catch it, after the build). The locked project costs copying the converter's
    pins by hand when an edition moves to a new llama.cpp.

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
  - **An F32 copy for the F32 path:** that path only checks the engine, against the real
    model; not worth a second file.
- **Crates where they're as good:** our own code only where a crate can't give what an edition
  needs (`no_std`, fixed operation order, bits written down in our docs); each case and its
  reason is in ENGINE.md, *Our own code, and why*.
- **GGUF loader:** ours or a light crate; parsing doesn't touch the numerics.
- **API, deliberately thin:** `open` a GGUF as a `Model` (weights and tokenizer, never changed;
  Q8_0 behind one trait, and F32 for the tools only), and make two kinds of slot from it: a
  `Decoder` (`start(address)`, `next() -> token, probability`, `bytes(token)`) and an `Encoder` (`start(text)`,
  `step()` until it gives the address), each owning its KV cache and a handle on the weights, so
  nothing is ever passed alongside the wrong thing (ENGINE.md, *API*). The raw forward pass is
  public only to the tools, behind a feature. Pages are the app's business, not the engine's.
  - **Rejected: one document slot owned by the engine** (open, decode and find all sharing it,
    as the POC's memory plan had it). A find would then close the open document, and decoding
    would disturb a find under way. Separate slots make that impossible by construction, and any
    number of them costs nothing until made: how many the app holds is a memory question
    (*Memory*), not the API's.
  - **Rejected: a `Document` value borrowing the model.** A borrow ties the slot's lifetime to
    the weights', which a worker holding state between messages can't express, and a model and
    its slots couldn't be stored side by side. Slots own a handle (an `Arc`) instead.
  - **Rejected: slots taking the model on every call** (the first version of this API: `Library`
    plus `dec.next(&lib)`). A slot could be stepped with another library than the one that made
    it: a wrong vocabulary panics, other weights give a wrong document. Only a doc comment
    prevented it.
  - **Rejected: an enum over the paths** (`Model` / `ModelState`), stepping a state passed beside
    its weights. Every call matched the pair and panicked on a mismatch the types could have ruled
    out, and every new method needed an arm per path.
  - **Rejected: public typed models** (`Q8Model`, `F32Model`) with an erased wrapper for a path
    chosen at run time. Callers would be tied to a quantization, and the wrapper would be a second
    way to do the same thing. The trait object is the only way.
  - **Rejected: the cap fixed when the model is opened.** It doesn't stop a caller passing
    another one, so it protects nothing; the edition's cap is the `CAP` constant, and each slot
    takes its own.
  - **Rejected: passing the GGUF parser's errors through.** The app can't act on which tensor is
    missing; it gets `File` or `Unsupported`, and `likely info` shows the detail.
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

- **Context 4,096 tokens** (the cap; after launch, also the rolling window); why, in Model and weights.
- **One KV slot in the budget:** the engine gives every decoder and encoder its own KV cache
  (Engine, *API*), but 200 MB fits one at the full cap. Only the current document keeps decoder
  state; opening another document reuses its decoder. Caching other documents' state would cost
  a full KV each for little gain. A find running while a document stays open needs a second
  slot, about 245 MB in all: whether the app does that, or the budget grows, is decided with the
  app (ROADMAP, Phase 4).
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

## Pages and navigation

- **Pages of 256 tokens, presentation only:** page size is not part of the mapping and changing it
  changes no address.
- **Cut on characters of the full decoded text,** not per page's tokens, so a character spanning
  two tokens (emoji, CJK) is never split.
- **On demand:** NEXT continues the decoder exactly where it stopped. STOP is checked between
  tokens, so a stopped page resumes on the next NEXT and matches an uninterrupted decode.
- **Prefetch, one page ahead only:** the next page is retrieved in the background while the
  reader reads the current one (a page takes longer to read than to retrieve, until deep pages).
  It never runs further, so going deep stays the reader's choice.
- **URL:** `#e=<edition>&a=<address>`, no page: shared links and reloads open page 1.
  Back/forward, PREV and ← move only within pages already retrieved; NEXT and → retrieve one page
  further. No "go to page" control anywhere.
  - **Rejected for `v1`: deep links** (`&p=<page>`). Page p means decoding every page before it,
    so a link to page 8 (about 2,000 tokens) would spin the CPU for most of a minute before
    showing anything. Maybe later, with a loading bar, at very low priority (ROADMAP, Phase 9).

### Rolling context (after launch: ROADMAP, Phase 10)

Lifts the link between context and document length: keep decoding past 4,096 tokens with a
fixed-size context. Deterministic as long as the window rule is part of the edition.
**Compatible with `v1`:** a document's first 4,096 tokens don't change, so every `v1` address
shows the same pages, and so it can come after launch (deferred from Phase 1b: before
launch it would only have added engine and UI work). Two differences, both at the cap: a
document that ran to the cap continues past it; and a found text that reaches the cap, which
`v1` encodes without end-of-text, decodes to that text plus a continuation, while finding it
again appends end-of-text and gives a new address. Texts below the cap find the same address.
**Open until then:** whether rolling context ships inside `v1` or as a new edition that declares
`v1` compatible (no "page differs" warning, the URL kept); the edition rules (Determinism and
editions) have no such case yet.

- **Rolling KV cache with one attention sink** (StreamingLLM style): keep the first token (token 0
  at position 0, a natural sink) plus the last W tokens, W + 1 entries in all, and evict the
  oldest window entry each step with no recomputation. Cost per token stays at the cost at
  context W: flat speed, fixed memory. A document is unchanged until its context passes W + 1
  entries.
- **RoPE:** window keys keep their absolute positions (rotated once; only distances matter). Sink
  keys are stored unrotated and rotated each step as if just before the window, so their distance
  never exceeds W. Positions grow without bound, so `sin`/`cos` are our own (f64, fixed range
  reduction) rather than a table.
- **W = 4,096,** set by memory.
- **No token cap:** documents run until end-of-text or until the reader stops pressing NEXT. Pages
  show no total (`PAGE 12`, not `12/16`), and the `limit` state goes away. Find uses the same window
  rule, so texts of any length can be found.
- **Deep links, if Phase 9 adds them, stop at the old cap:** page 1,000 would mean about 1¾ hours
  of decoding.
- **Rejected:** re-reading the last W tokens every step (W model steps per token); sliding in jumps
  (re-reading W tokens every so often, as one batched prefill each time: quality dips after each
  jump).

## Stack and hosting

- **Cloudflare Workers with static assets** (not Pages, which Cloudflare is folding into Workers):
  one `wrangler` config for the app files, an R2 binding and the response headers.
- **Weights and engines in R2, not static assets:** static assets are capped at 25 MiB per file,
  and R2 has free egress, which matters when every visitor downloads the weights.
- **Served by the Worker on the same origin** (`/w/…` reads R2), so COOP/COEP needs no CORP/CORS
  on a second origin. `Cache-Control: immutable`, range requests, and `Content-Length` so the
  boot meter shows real progress.
- **COOP/COEP on every response from day one,** R2 files included: needed for WASM threads, easy
  to set from the start, awkward to add later.
- **The GGUF is served uncompressed** (`application/octet-stream`): compression on the fly would
  drop `Content-Length` and break range requests. App assets may be compressed.
- **No byte-changing optimisations:** Rocket Loader and the like stay off.
- **Cloudflare set up from the repo, by the smallest means:** the planned setup is one DNS zone,
  two R2 buckets and one Worker, and it isn't expected to change.
  - The Worker, its R2 binding, the headers and the custom domain (with its DNS record) go in
    `wrangler.jsonc` (Phase 2.5).
  - The buckets go in `tools/cloudflare.py` (`tools/README.md`): run by hand, every step
    idempotent (create if missing; the r2.dev switch and the lock rules are PUTs that set the
    whole value), so running it again changes nothing. Public `likely-editions` (r2.dev on,
    locked) and private `likely-sources` (r2.dev off, locked), each lock on the whole bucket. Standard
    library only; wrangler's config can't express r2.dev access or locks. Access is wrangler's
    login (`wrangler auth token`), so there's no token to create and store by hand;
    `CLOUDFLARE_API_TOKEN` still works where there's no login.
  - The objects aren't infrastructure: the edition record already says what should exist and
    its hash, so the upload belongs to `weights.py`.
  - **R2's URL and keys aren't in the repo.** The keys are secrets. The r2.dev URL isn't (anyone
    downloading sees it), but it's deployment-specific, not part of the project: the repo says
    what the files are (the edition record's hashes), not where one deployment keeps them. The
    custom domain (Phase 2.5) is different: it's the site itself, and goes in `wrangler.jsonc`.
    The tools read `LIKELY_R2_URL` and the upload keys from the environment or a git-ignored
    `.env` at the root; CI gets the URL as a repository variable (not a secret: nothing to hide).
    Rejected: the URL in the edition record or `tools/README.md` (public, and it would outlive
    the switch to the custom domain in the record's history); `.cache/` (a cache, wiped freely).
  - Adding the zone is a one-time step done by hand, since the registrar's nameservers change
    anyway.
  - **Rejected: OpenTofu / Terraform** (Cloudflare provider v5, which has R2 buckets, locks and
    r2.dev). A new binary and a state file for about five resources, and a bootstrap problem:
    state kept in R2 needs a bucket created by hand before the tool can run. The Worker would
    still be best left to wrangler, so two places would describe the setup. Worth reconsidering
    if it grows (more DNS, WAF rules, several zones).
  - **Rejected: our own check/apply tool** (desired state in a TOML, a diff against the live
    settings). Its one gain is noticing changes made in the dashboard, which for a config that
    doesn't change isn't worth writing; running the setup again resets them.
  - **Rejected: Pulumi and Alchemy:** the same as OpenTofu, with a heavier engine or a younger
    tool.
  - **Rejected: wrangler's commands for the buckets:** wrangler only arrives with the Worker,
    and `r2 bucket create` fails on an existing bucket, so idempotence would mean parsing its
    error output.
- **Front end: TypeScript + Vite, no UI framework.** A fixed grid with about ten states is plain TS
  modules and a small state machine (app logic separate from the DOM), reusing `crt.css` and
  `crt-layout.js` (ported to TS). Vite handles module workers, `.wasm` and hashed filenames, and
  its dev server is configured to send COOP/COEP (`server.headers`); `wrangler dev` for a
  production-like check.
- **Rust → WASM via `wasm-bindgen`;** one script builds the WASM, then the app.
- **Tests:** Rust tests and test vectors for the engine (ENGINE.md, *Validation*); Vitest for TS
  logic (paging, URL state, state machine); Playwright for the cross-browser fingerprint check.
- **Repository:** `engine/` (Cargo workspace, crates in ENGINE.md; Rust pinned in
  `rust-toolchain.toml` since the engine build is part of an edition), `app/` (the front end, with
  its own `package.json`), `docs/` (these notes and the UI reference), `poc/` (kept runnable as a
  reference). Public, dual-licensed MIT OR Apache-2.0.
  - **Rejected for now: Prettier over the whole repo** (JS, HTML, CSS, JSON, YAML and Markdown,
    checked in CI, with hooks to format before a push). It was built and tested (2026-12-05), then
    dropped: a root `package.json`, a pinned Node, a CI job and two hooks are a lot of tooling
    for a repo that is mostly Rust and prose, and every edit would risk formatting diffs that
    cost review time and tokens. Rust stays under `cargo fmt`, checked in CI. Worth another look
    once `app/` has enough TypeScript to need a formatter; `deno fmt` was the alternative
    considered then.

## The screen

Specified in [design/UI.md](design/UI.md), with `crt.css`, `crt-layout.js` and `reference.html`
(every state, fake data) next to it. In short: a phosphor CRT terminal in the style of an 80s
library catalogue terminal; function keys that are also buttons, no typed commands; a 26-row grid
fitted to the screen; surprisal shading (a token's brightness follows its cost in bits). Pages are
*retrieved*, never written or generated. Round 1 of the design exploration is at git tag
`design-round-1`.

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
