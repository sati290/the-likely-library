# Overview

The components, the contracts between them, the main flows and the invariants every part relies
on. Boundaries only: each topic spec holds the internals.

## Components

| Component | Code | Spec |
|---|---|---|
| Engine: GGUF, forward pass, tokenizer, coder, API | `engine/likely-engine` | [engine.md](engine.md), [engine-api.md](engine-api.md), [coder.md](coder.md), [model.md](model.md) |
| Validation tools: reference files, logit comparison, ppl, traces | `engine/likely-engine-validation` | [validation.md](validation.md) |
| Native CLI `likely` | `engine/likely-cli` | [validation.md](validation.md) |
| WASM build | `engine/likely-wasm` | [engine.md#wasm-build](engine.md#wasm-build) |
| Weights pipeline and validation tools | `tools/`, `editions/` | [model.md#weights-pipeline](model.md#weights-pipeline), [validation.md](validation.md) |
| R2 buckets | `tools/cloudflare.py` | [hosting.md#r2](hosting.md#r2) |
| Worker (Web Worker) | Status: planned (Phase 3) | [engine-api.md#worker](engine-api.md#worker) |
| App | `app/`, Status: planned (Phase 4) | [library.md](library.md), [../ui/README.md](../ui/README.md) |
| Cloudflare Worker | Status: planned (Phase 2.5) | [hosting.md](hosting.md) |
| Proof of concept | `poc/` | [../records/poc.md](../records/poc.md) |

## Contracts

- **Engine API:** `Load` (streams the GGUF in, hashing it), `open(bytes) → Model`, which makes `Decoder` and `Encoder` slots: [engine-api.md#api](engine-api.md#api).
- **Worker protocol:** `load`, `open`, `next`, `stop`, `find`, `selftest`: [engine-api.md#worker](engine-api.md#worker).
- **URL:** `#e=<edition>&a=<address>`: [library.md#url](library.md#url).
- **Address:** base32, implicit trailing zeros: [library.md#address](library.md#address).
- **Edition:** what it pins and how it is checked: [editions.md#what-an-edition-is](editions.md#what-an-edition-is).
- **Edition record:** `editions/<edition>.toml`: [model.md#weights-pipeline](model.md#weights-pipeline).
- **R2 keys:** `<edition>/<sha256>.gguf`: [hosting.md#r2](hosting.md#r2).

## Flows

- **Load:** the app streams the edition's GGUF into the worker's pre-allocated WASM memory, hashes
  it on the way, and opens it as a `Model`; one decoder slot is allocated with it.
- **Open (decode):** the address is parsed into bits; the decoder runs the forward pass from
  token 0 and the coder picks each token from the point, until end-of-text or the cap. The app
  pages the streamed bytes.
- **Find (encode):** the text is tokenized, end-of-text appended, and the encoder narrows the
  interval token by token; its shortest point is the address.

## Invariants

- Every address decodes to a document, and every text up to the cap has an address.
- The numerics are the engine's, in one fixed order, so every platform gives the same bits:
  [editions.md](editions.md).
- Decoding never tokenizes; the tokenizer only decides find's result.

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
