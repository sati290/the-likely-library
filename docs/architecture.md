# Architecture

The rules every design must meet, what the library is, its components and the contracts between
them, and how determinism and editions hold it together. Internals are documented in the code; why
each choice was made is in [decisions/](decisions/README.md).

## Principles

1. **An edition is frozen the moment its first address is shared.** So everything that touches
   numerics comes first and is proved bit-identical across platforms before UI is built on it. UI
   can change forever; an engine change after the freeze means a new edition ([Editions](#editions)).
2. **The numerics are ours, in one fixed order.** A different kernel, reduction order or library
   version re-addresses every document, so the engine owns all of it ([Determinism](#determinism)).
3. **Prefer standards** (file formats, conventions, tools) unless they carry a significant runtime
   or implementation cost. Example: weights as GGUF with standard ggml types, not a format of our
   own.
4. **A toy first and foremost.** No long-term promises: old editions may or may not stay available,
   and until `v1` no address is stable.
5. **The full loop works before any design.** An unstyled app runs the real engine from the real
   hosting, end to end, before the CRT look is touched.

## The library

A library of every possible text, where address length follows a language model's probabilities.
An address is a point read by an arithmetic **decoder** driven by the model's next-token
distribution; **find** runs the **encoder** on a text and returns the shortest point that decodes
back to it. A text's shortest address is about −log₂ P(text) bits. Decoding random bits is sampling
at temperature 1, so random addresses read like plausible text, and gibberish lives only at long
addresses. The guarantee runs one way: every text gets an address about as long as its cost, but a
short address is not a likely page.

### Address

A base32 string (`0-9a-v`, 5 bits per character), read as the binary fraction `0.<bits>` followed
by implicit trailing zeros: any string in the alphabet is valid, and appending `0`s never changes the
document. Read case-insensitively, skipping whitespace and `- . : /`
([0001](decisions/0001-base32-address.md)).

### Mapping

- **Document:** decoding starts from token 0 (`<|endoftext|>`, also the BOS) and runs until the
  model emits end-of-text or the **token cap of 4,096** is reached.
- **Find** tokenizes the text with the **standard tokenization**, appends end-of-text (unless the
  text reaches the cap) and encodes it. Other token splits reach the same text at other addresses
  ([0003](decisions/0003-find-standard-tokenization.md)). Bytes no token has are dropped, and find
  says so.
- **Every address has a document and every text up to the cap has an address.** Many addresses
  share a document. Once a document ends, the final interval gives its shortest address.
- **Sub-intervals in token-id order,** every token's frequency at least 1, so every point decodes
  and there is no order of addresses to browse ([0002](decisions/0002-token-id-order.md),
  [0007](decisions/0007-coder-exp-and-frequencies.md)).
- **Random document:** 2,048 random bits (`crypto.getRandomValues`), a 410-character address.
- **Tokens are bytes:** a token can hold part of a UTF-8 character; the app decodes the stream with
  a streaming `TextDecoder`. Pages are presentation only: page size changes no address
  ([0004](decisions/0004-pages-and-url.md)).

## Components

| Component | Code | Commands |
|---|---|---|
| Engine: GGUF, forward pass, tokenizer, coder, API (`no_std`, one thread, no `unsafe`) | `engine/likely-engine` | [engine/README.md](../engine/README.md) |
| Validation tools: reference files, logit comparison, ppl, traces | `engine/likely-engine-validation` | [engine/README.md](../engine/README.md) |
| Native CLI `likely` | `engine/likely-cli` | [engine/README.md](../engine/README.md) |
| WASM build (raw exports for the bench page today) | `engine/likely-wasm`, `engine/web/` | [engine/README.md](../engine/README.md) |
| Weights pipeline, R2 buckets, reference dumps, test vectors | `tools/`, `editions/` | [tools/README.md](../tools/README.md) |
| UI reference: the CRT design and the CSS/JS to reuse | `docs/ui/` | [ui/README.md](ui/README.md) |
| Proof of concept | `poc/` | [research/poc.md](research/poc.md) |
| Cloudflare Worker | — | Status: planned ([Phase 2.5](roadmap.md#25-cloudflare-skeleton)) |
| Web Worker | — | Status: planned ([Phase 3](roadmap.md#3-wasm-and-worker)) |
| App (TypeScript + Vite) | `app/` | Status: planned ([Phase 4](roadmap.md#4-bare-app-no-css)) |

The model is SmolLM2-135M base, Q8_0 weights and KV cache, context 4,096
([0014](decisions/0014-smollm2-135m-q8-0.md)), as a GGUF we build ourselves from pinned sources
([0015](decisions/0015-gguf-built-by-us.md)). The weights are not in git.

## Contracts

- **Engine API:** `Load` streams the GGUF into a caller-allocated buffer and hashes it (SHA-256);
  `open(bytes) → Model`; a model makes `Decoder` (address → tokens) and `Encoder` (text → address)
  slots, each owning its KV cache for its cap. The document rules live in the engine, so the CLI and
  the app share them; pages are the app's business ([0022](decisions/0022-thin-api-owned-slots.md),
  [0036](decisions/0036-load-caller-buffer.md)).
- **Worker protocol** (Status: planned, [Phase 3](roadmap.md#3-wasm-and-worker)): `load` (progress), `open(addr)`, `next` (streams
  `{bytes, bits}` per token), `stop`, `find(text)`, `selftest`. The UI thread never blocks.
- **URL:** `#e=<edition>&a=<address>`, no page: shared links and reloads open page 1
  ([0004](decisions/0004-pages-and-url.md)). Until `v1` the edition is `dev`.
- **Edition record:** `editions/<edition>.toml`: sources (repo, commit, SHA-256 per file),
  llama.cpp tag and commit, the build commands, each GGUF's SHA-256, which GGUFs are published.
- **R2:** bucket `likely-editions` (public) holds `<edition>/<sha256>.gguf` with its license, and
  from `v1` the engine `.wasm`; bucket `likely-sources` (private) keeps every source file as
  `<sha256>`. Both carry an indefinite lock: nothing is overwritten or deleted
  ([0013](decisions/0013-immutable-r2-keys.md)). The URL and keys stay out of the repo
  (`LIKELY_R2_URL`, a git-ignored `.env`; [0029](decisions/0029-r2-url-out-of-repo.md)).

## Flows

- **Load:** the app streams the edition's GGUF into the worker's pre-allocated WASM memory, hashes
  it on the way, and opens it; one decoder slot is allocated with it. Weights, one KV slot and
  scratch fit a 200 MB budget, allocated once, so a device that can't afford it fails at boot
  ([0026](decisions/0026-memory-budget.md)).
- **Open:** the address is parsed into bits; the decoder runs the forward pass from token 0 and the
  coder picks each token from the point, until end-of-text or the cap. The app pages the bytes.
- **Find:** the text is tokenized, end-of-text appended, and the encoder narrows the interval, 16
  tokens per batch; its shortest point is the address.

```mermaid
flowchart LR
  UI[App, main thread] -- worker protocol --> W[Web Worker]
  W -- engine API --> E[likely-engine WASM]
  E --- G[(GGUF in WASM memory)]
  R2[(R2: GGUF, .wasm)] -- Cloudflare Worker /w/ --> UI
  T[tools/weights.py] -- upload --> R2
  T -- reads --> ED[editions/*.toml]
  CLI[likely CLI] -- engine API --> E2[likely-engine native]
```

## Determinism

Every platform must give the same bits ([0009](decisions/0009-fixed-operation-order.md)).

- **Plain IEEE-754 float maths only:** no FMA contraction, no relaxed SIMD, no reductions split
  across threads, no libraries that pick code paths per CPU, no libm on the coding path (our own
  `exp`, `sqrt`, `sin`, `cos`).
- **One fixed operation order everywhere,** native and WASM, scalar and SIMD: the order is
  documented in `engine/likely-engine/src/kernels.rs`. SIMD vectorizes across output rows, never
  within a sum.
- **One thread** ([0037](decisions/0037-one-thread.md)). If threads come back, they split matrix
  multiplies by output row and attention by head only.
- **Batching is safe by construction:** nothing mixes tokens except attention, which reads the same
  quantized cache a one-token step reads; a test checks batched logits against one-token steps, bit
  for bit ([0010](decisions/0010-batching-safe.md)).
- **No numerics in TypeScript:** coder, `exp`, quantization and tokenizer all live in the engine
  ([0011](decisions/0011-no-numerics-in-typescript.md)).
- **Decoding never tokenizes.** The tokenizer only decides which address find returns, so a
  tokenizer change never changes what a shared address opens.

## Editions

An edition is everything that defines the library: the model and weights (the GGUF's hash, which
covers the tokenizer), the engine commit (every kernel's operation order, `exp`, the pinned Rust in
`engine/rust-toolchain.toml`), the coder constants and the token cap. Page size is not part of it
([0012](decisions/0012-editions.md)).

- **Frozen when its first address is shared** (`v1`, Phase 6). After that, an engine change must
  reproduce every `v1` golden fingerprint, or it is a new edition.
- **Links carry the edition.** An unsupported edition opens the address in the current one with a
  warning, and the URL switches to the current edition (Status: planned, [Phase 6](roadmap.md#6-edition-freeze-v1)).
- **The client checks the weights' hash** after download. Old editions might be kept, no promises.

## Validation

"Correct" means close to llama.cpp on the same GGUF; "deterministic" means bit-identical
everywhere, which is what an edition needs.

- **Fingerprints:** 32-bit FNV-1a over every logit (the forward pass) or every frequency table (the
  coder). Same fingerprint, same library. Golden values are checked natively and under wasmtime,
  scalar and SIMD128; an intended change to the numerics updates them in the same commit.
- **Tiny test model** (`engine/testdata/tiny.gguf`, 81 KB, from `tools/tiny.py`): the engine, API
  and CLI tested in milliseconds with no download ([0024](decisions/0024-tiny-test-model.md)).
- **Drift check in CI:** the real model's tests run on the GGUF from R2
  ([0033](decisions/0033-drift-check-in-test-steps.md)).
- **Against llama.cpp,** locally: the engine spike's criteria as regression tests
  ([research/engine-spike.md](research/engine-spike.md#criteria)).
- **Everywhere the same** (Status: planned, [Phase 3](roadmap.md#3-wasm-and-worker)): the same fingerprints in Node and headless
  Chrome and Firefox in CI; Safari by hand.
