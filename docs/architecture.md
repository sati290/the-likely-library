# Architecture

The rules every design must meet, the components and the contracts between them. How each part
works is in its code; why, in [decisions/](decisions/README.md).

## Principles

1. **An edition is frozen once its first address is shared** ([Editions](#editions)).
2. **The numerics are ours, in one fixed order** ([Determinism](#determinism)).
3. **Prefer standards** (formats, conventions, tools) unless they cost significant runtime or
   implementation effort.
4. **A toy first and foremost:** no long-term promises, and no address is stable before `v1`.

## The library

Every possible text, at an address whose length follows a language model's probabilities: an
address is a point that an arithmetic decoder, driven by the model, turns into a document, and find
encodes a text into its shortest address. Every address has a document and every text up to the
cap has an address.

## The look

Where libraryofbabel.info is plain mathematics, this library is a retro high-tech counterpart: an
80s library catalogue terminal on a phosphor CRT, one glowing colour on black, a monospace font and
a fixed row of function keys, so the reader never types a command. The screen is a grid of whole
rows, and by default a token's brightness follows the bits it cost. The reader's options (phosphor,
font, effects) are kept in their browser, and an about line sits under the monitor.
Every text is already on the shelves, so a page is *retrieved*, never written or generated.

## Components

Commands for each are in the `README.md` next to its code.

| Component | Code |
|---|---|
| Engine: GGUF, forward pass, tokenizer, coder, API | `engine/likely-engine` |
| Validation tools | `engine/likely-engine-validation` |
| Native CLI `likely` | `engine/likely-cli` |
| WASM build: the wasm-bindgen API | `engine/likely-wasm` |
| Engine browser build: `.wasm`, glue and `.d.ts` | `tools/engine.py` |
| Weights pipeline, R2, reference dumps, test vectors | `tools/`, `editions/` |
| Cutting an edition: weights, golden engine, self-test values, R2 | `tools/edition.py`, `tools/selftest.mjs`, `tools/check_editions.py` |
| Proof of concept | `poc/` ([research/poc.md](research/poc.md)) |
| Cloudflare Worker | `app/worker/` |
| Web Worker: the engine off the UI thread | `app/src/engine/` |
| App, with the build's edition (`app/edition.ts`) | `app/src/` |

```mermaid
flowchart LR
  ED[editions/*.toml] --> T[tools/weights.py] -- upload --> R2[(R2: GGUF, engine)]
  TE[tools/engine.py] -- engine --> R2
  ED --> TC[tools/edition.py] -- cut: weights, engine --> R2
  ED -- build time --> APP
  R2 -- download --> CLI[likely CLI, tests] -- engine API --> E[likely-engine]
  R2 -- same origin --> CF[Cloudflare Worker] --> APP[App] -- worker protocol --> W[Web Worker] -- engine API --> EW[likely-engine WASM]
```

## Contracts

- **Engine API** (`likely-engine`'s public items): the one way into the engine, for the CLI, the
  tests and the WASM build. `likely-wasm` is the same API one to one; the app is typed by the
  `.d.ts` generated from it.
- **Worker protocol** (`app/src/engine/protocol.ts`): jobs run one at a time in the order sent,
  each ending in one outcome; `stop` cancels the running job and the queue
  ([0051](decisions/0051-worker-protocol.md)). Only a find short of memory leaves a worker usable
  after a failure; otherwise a new worker does again what failed
  ([0052](decisions/0052-only-find-slot-fallible.md),
  [0064](decisions/0064-error-popup-after-the-load.md)).
- **URL:** `#e=<edition>&a=<address>`, in the fragment
  ([0058](decisions/0058-url-fragment-edition-address.md)).
- **Edition record** (`editions/<edition>.toml`): what an edition's weights are built from, their
  hashes and, but for `dev`, its golden engine build
  ([0053](decisions/0053-one-command-cuts-an-edition.md)) and its self-test's golden values
  ([0066](decisions/0066-self-test-golden-values-in-the-record.md)). The app bundles the record it
  serves.
- **R2:** `<edition>/<sha256>.gguf`, and the engine's `.wasm` and glue `.js` under the `.wasm`'s
  hash; immutable ([0013](decisions/0013-immutable-r2-keys.md),
  [0047](decisions/0047-engine-wasm-and-glue-per-edition.md)). R2's URL and keys stay out of the
  repo ([0029](decisions/0029-r2-url-out-of-repo.md)).
- **Site:** the app at `/`, R2's objects at `/w/<key>` ([Hosting](#hosting)).

## Hosting

One Cloudflare Worker serves the app and, under `/w/<key>`, R2's objects unchanged and cached as
immutable, from one origin, cross-origin isolated
([0041](decisions/0041-one-worker-same-origin.md), [0046](decisions/0046-cloudflare-vite-plugin.md)).
CI deploys it from main, to its `workers.dev` URL until the custom domain (Status: planned,
[Phase 8](roadmap/8-launch.md)). Each pull request that changes the site gets a preview on the
deployed edition first ([0062](decisions/0062-pr-previews-on-the-deployed-edition.md)).

## Determinism

Every platform gives the same bits: no FMA, relaxed SIMD, split reductions or libm; one fixed
operation order, natively and in WASM, scalar and SIMD; one thread, and if threads come back,
they split work by output row or attention head only
([0009](decisions/0009-fixed-operation-order.md), [0037](decisions/0037-one-thread.md)). Batching
never changes a result ([0010](decisions/0010-batching-safe.md)). Decoding never tokenizes.

## Editions

An edition is everything that changes what an address opens: the weights (their hash covers the
tokenizer), the engine build, the pinned Rust and the token cap. After the freeze, an engine
change that alters any golden fingerprint is a new edition.

Every edition but `dev` is made by one command and never changes once its engine is pinned
([0053](decisions/0053-one-command-cuts-an-edition.md)). `dev` is local only. The deployed site
runs `v1`, frozen; before an edition is frozen, the site runs its pinned release candidates
(`v1-rc1`, …) ([0048](decisions/0048-deployed-site-on-v1-rc-editions.md)).

## Validation

Golden fingerprints (FNV-1a over every logit, or every frequency table) are checked on every
target: natively, under wasmtime (scalar and SIMD128) and in the browsers, on a tiny test model
and, in CI, the real one ([0024](decisions/0024-tiny-test-model.md),
[0033](decisions/0033-drift-check-in-test-steps.md)). The app's self-test round-trips a sentence
in any browser ([0060](decisions/0060-self-test-in-the-open-documents-decoder.md)) and checks it
against the edition's golden values
([0066](decisions/0066-self-test-golden-values-in-the-record.md)), and each
preview passes it on the real model ([0062](decisions/0062-pr-previews-on-the-deployed-edition.md)).
Closeness to llama.cpp is checked locally
([research/engine-spike.md](research/engine-spike.md#criteria)). An intended change to the numerics
updates the golden values in the same commit.
