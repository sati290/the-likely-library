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

## Components

| Component | Code | Commands |
|---|---|---|
| Engine: GGUF, forward pass, tokenizer, coder, API | `engine/likely-engine` | [engine/README.md](../engine/README.md) |
| Validation tools | `engine/likely-engine-validation` | [engine/README.md](../engine/README.md) |
| Native CLI `likely` | `engine/likely-cli` | [engine/README.md](../engine/README.md) |
| WASM build | `engine/likely-wasm`, `engine/web/` | [engine/README.md](../engine/README.md) |
| Weights pipeline, R2, reference dumps, test vectors | `tools/`, `editions/` | [tools/README.md](../tools/README.md) |
| Proof of concept | `poc/` | [research/poc.md](research/poc.md) |
| Cloudflare Worker | `cloudflare/` | [cloudflare/README.md](../cloudflare/README.md) |
| Web Worker | — | Status: planned ([Phase 3](roadmap/3-wasm-and-worker.md)) |
| App | `app/` | Status: planned ([Phase 4](roadmap/4-bare-app.md)) |

```mermaid
flowchart LR
  ED[editions/*.toml] --> T[tools/weights.py] -- upload --> R2[(R2: GGUF)]
  R2 -- download --> CLI[likely CLI, tests] -- engine API --> E[likely-engine]
  R2 -- same origin --> CF[Cloudflare Worker] -.-> APP[App] -. worker protocol .-> W[Web Worker] -. engine API .-> EW[likely-engine WASM]
```

Dotted: planned.

## Contracts

- **Engine API** (`likely-engine`'s public items): the one way into the engine, for the CLI, the
  tests and the WASM build. The document rules live behind it.
- **Worker protocol** between the app and the Web Worker (Status: planned,
  [Phase 3](roadmap/3-wasm-and-worker.md)).
- **URL:** carries the edition and the address (Status: planned, [Phase 4](roadmap/4-bare-app.md)).
- **Edition record** (`editions/<edition>.toml`): what an edition's weights are built from, and
  their hashes.
- **R2:** `<edition>/<sha256>.gguf`, immutable ([0013](decisions/0013-immutable-r2-keys.md)); its
  URL and keys stay out of the repo ([0029](decisions/0029-r2-url-out-of-repo.md)).
- **Site:** the app at `/`, R2's objects at `/w/<key>` ([Hosting](#hosting)).

## Hosting

One Cloudflare Worker serves everything from one origin: the app from static assets, and the public
R2 bucket's objects under `/w/<key>`. Every response is cross-origin isolated (COOP `same-origin`,
COEP `require-corp`); R2's objects are served uncompressed, with `Content-Length`, byte ranges and
an immutable `Cache-Control` ([0041](decisions/0041-one-worker-same-origin.md)). A deployed site
is Status: planned ([Phase 2.5](roadmap/2.5-cloudflare-skeleton.md)).

## Determinism

Every platform gives the same bits: no FMA, relaxed SIMD, split reductions or libm; one fixed
operation order, natively and in WASM, scalar and SIMD; one thread, and if threads come back,
they split work by output row or attention head only
([0009](decisions/0009-fixed-operation-order.md), [0037](decisions/0037-one-thread.md)). Batching
never changes a result ([0010](decisions/0010-batching-safe.md)). Decoding never tokenizes.

## Editions

An edition is everything that changes what an address opens: the weights (their hash covers the
tokenizer), the engine commit, the pinned Rust and the token cap. After the freeze, an engine change
that alters any golden fingerprint is a new edition.

## Validation

Golden fingerprints (FNV-1a over every logit, or every frequency table) are checked natively and
under wasmtime, scalar and SIMD128, on a tiny test model and, in CI, the real one
([0024](decisions/0024-tiny-test-model.md), [0033](decisions/0033-drift-check-in-test-steps.md)).
Closeness to llama.cpp is checked locally
([research/engine-spike.md](research/engine-spike.md#criteria)). An intended change to the numerics
updates the golden values in the same commit.
