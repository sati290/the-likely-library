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
| WASM build: the wasm-bindgen API | `engine/likely-wasm` | [engine/README.md](../engine/README.md) |
| Engine browser build: `.wasm`, glue and `.d.ts` | `tools/engine.py` | [tools/README.md](../tools/README.md) |
| Weights pipeline, R2, reference dumps, test vectors | `tools/`, `editions/` | [tools/README.md](../tools/README.md) |
| Cutting an edition: weights, golden engine, R2 | `tools/edition.py`, `tools/check_editions.py` | [tools/README.md](../tools/README.md) |
| The build's edition, from its record | `app/edition.ts` | [app/README.md](../app/README.md) |
| Proof of concept | `poc/` | [research/poc.md](research/poc.md) |
| Cloudflare Worker | `app/worker/` | [app/README.md](../app/README.md) |
| Web Worker: the engine off the UI thread | `app/src/engine/` | [app/README.md](../app/README.md) |
| App | `app/src/` | [app/README.md](../app/README.md) |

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
  tests and the WASM build. The document rules live behind it. The WASM build's wasm-bindgen API
  (`likely-wasm`) is the same API one to one, its errors thrown as JS `Error`s named by kind; the
  app is typed by the `.d.ts` generated from it.
- **Worker protocol** between the app and the Web Worker (`app/src/engine/protocol.ts`): jobs
  `load`, `open`, `random`, `next(count)` and `find`, run one at a time in the order sent, each
  answered by its progress or tokens and then one outcome; `stop` cancels the running job and the
  queue ([0051](decisions/0051-worker-protocol.md)). `random` opens the address of 2,048 random
  bits, drawn in the worker ([0056](decisions/0056-random-job.md)). The worker downloads the GGUF itself, keeps it in the
  Cache API ([0055](decisions/0055-gguf-in-cache-api.md)), and checks its hash. A worker loads once; only a find short of memory leaves it working after a failure, and
  otherwise the app shows an error and retries in a new one ([0052](decisions/0052-only-find-slot-fallible.md)),
  then does again what failed ([0057](decisions/0057-retry-does-again-what-failed.md)).
- **URL:** `#e=<edition>&a=<address>`, in the fragment, no page: a link opens page 1, and one for
  another edition opens nothing ([0058](decisions/0058-url-fragment-edition-address.md)). Opening a
  document pushes a history entry; back and forward open the entry's address again.
- **Edition record** (`editions/<edition>.toml`): what an edition's weights are built from, and
  their hashes; for any edition but `dev`, also `[engine]`, its golden build's hash and commit,
  which `tools/edition.py cut` appends ([0053](decisions/0053-one-command-cuts-an-edition.md)).
  The app bundles the record of the edition it serves.
- **R2:** `<edition>/<sha256>.gguf`, and the engine as `<edition>/<sha256>.wasm` with its
  wasm-bindgen glue `<edition>/<sha256>.js`, both under the `.wasm`'s hash, immutable ([0013](decisions/0013-immutable-r2-keys.md),
  [0047](decisions/0047-engine-wasm-and-glue-per-edition.md)); the app imports the glue from `/w/`
  at runtime, typed by the `.d.ts` built with it. R2's URL and keys stay out of the repo
  ([0029](decisions/0029-r2-url-out-of-repo.md)).
- **Site:** the app at `/`, R2's objects at `/w/<key>` ([Hosting](#hosting)).

## Hosting

One Cloudflare Worker serves everything from one origin, cross-origin isolated: the app as static
assets, and the public R2 bucket's objects under `/w/<key>`, unchanged and cached as immutable
([0041](decisions/0041-one-worker-same-origin.md), [0046](decisions/0046-cloudflare-vite-plugin.md)).
Until the custom domain (Status: planned, [Phase 8](roadmap/8-launch.md)), it's the Worker's
`workers.dev` URL, deployed from CI and checked by a smoke test after each deploy
 ([app/README.md](../app/README.md#deploying)). Each pull request that changes the site gets a
preview there first, a Worker version that is never deployed, on the deployed edition
([0062](decisions/0062-pr-previews-on-the-deployed-edition.md)).

## Determinism

Every platform gives the same bits: no FMA, relaxed SIMD, split reductions or libm; one fixed
operation order, natively and in WASM, scalar and SIMD; one thread, and if threads come back,
they split work by output row or attention head only
([0009](decisions/0009-fixed-operation-order.md), [0037](decisions/0037-one-thread.md)). Batching
never changes a result ([0010](decisions/0010-batching-safe.md)). Decoding never tokenizes.

## Editions

An edition is everything that changes what an address opens: the weights (their hash covers the
tokenizer), the engine commit, the pinned Rust and the token cap. Its engine is served as one
uploaded build, `.wasm` and glue ([0047](decisions/0047-engine-wasm-and-glue-per-edition.md)),
whose hash the record pins. After the freeze, an engine change that alters any golden fingerprint
is a new edition.

An edition but `dev` is made by one command, `tools/edition.py cut`, and never changes once its
engine is pinned ([0053](decisions/0053-one-command-cuts-an-edition.md)). `dev` is local only;
before `v1`, the deployed site runs pinned release candidates (`v1-rc1`, …)
([0048](decisions/0048-deployed-site-on-v1-rc-editions.md)), the one `app/.env.deploy` names; a
deploy of `dev` fails the build.

## Validation

Golden fingerprints (FNV-1a over every logit, or every frequency table) are checked natively and
under wasmtime, scalar and SIMD128, on a tiny test model and, in CI, the real one
([0024](decisions/0024-tiny-test-model.md), [0033](decisions/0033-drift-check-in-test-steps.md)).
The tiny model's coder fingerprints (`engine/testdata/golden.json`) are also checked on the app's
WASM build: in Node, through its wasm-bindgen API and the worker protocol, and in Chromium, Firefox
and Playwright's WebKit through the Web Worker. Playwright's WebKit isn't Safari.
On any browser, the app's self-test round-trips a sample sentence through find and open, and shows
the coder fingerprint to compare across browsers by hand
([0060](decisions/0060-self-test-in-the-open-documents-decoder.md)).
On each pull request's preview, the same three browsers load the deployed edition's real model
from R2 and pass the self-test ([0062](decisions/0062-pr-previews-on-the-deployed-edition.md)).
Closeness to llama.cpp is checked locally
([research/engine-spike.md](research/engine-spike.md#criteria)). An intended change to the numerics
updates the golden values in the same commit.
