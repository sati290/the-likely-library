# The Likely Library: implementation roadmap

From the POC to the real app. The POC settled what the library *is* (the mapping, determinism rules,
paging) and how it *looks* ([ui/](ui/README.md)). What's left is a new engine, the app on top of it, and a
first edition that never changes once published.

This file is the plan and its status: phases, tasks, gates and open questions. How things work
is in [spec/](spec/README.md), why in [decisions/](decisions/README.md), finished phases in
[records/phases.md](records/phases.md).

## The rules that shape the plan

**An edition is frozen the moment its first address is shared** (what defines one:
[spec/editions.md](spec/editions.md#what-an-edition-is)). So the plan front-loads everything that touches numerics, proves it
bit-identical across platforms, and only then builds UI on top. UI work can change forever; engine
work after the freeze means a new edition.

**Prefer standards** (file formats, conventions, tools) throughout the pipeline, unless they
carry a significant runtime performance or implementation cost. Example: weights as GGUF with
standard ggml types, rather than a format of our own.

**A toy first and foremost.** No long-term promises: old editions may or may not stay available,
and until `v1` no address is stable (POC and development addresses can break at any time).

**The full loop works before any design.** An unstyled app (plain HTML, no CSS) runs the real
engine, from the real hosting, end to end, before the CRT look is touched.

## Phases at a glance

| # | Phase | Ends with | Gate | |
|---|---|---|---|---|
| 0 | [Decisions and setup](records/phases.md#0-decisions-and-setup-) | Licenses, engine workspace, weights source | — | ✅ |
| 0.5 | [Model and quantization](records/phases.md#05-model-and-quantization-choice-llamacpps-tools-) | Model + GGUF chosen with llama.cpp's tools: 135M Q8_0, context 4,096 | **Choice made** | ✅ |
| 1 | [Engine spike](records/phases.md#1-engine-spike-gono-go-) | Go / no-go on our own Rust engine: **go** | **Go/no-go** | ✅ |
| 2 | Engine core | Native CLI that decodes and encodes, test vectors | Tests green natively | |
| 2.5 | Cloudflare skeleton | Worker + R2 serving the 145 MB GGUF with the right headers | — | |
| 3 | WASM and worker | Engine in a Web Worker, bit-identical to native | **Cross-browser identical** | |
| 4 | Bare app | Full loop in an unstyled page, deployed to Cloudflare | **Full loop works** | |
| 5 | App: design | The [ui/](ui/README.md) states on top of the bare app | — | |
| 6 | Edition freeze | `v1` constants fixed, weights and engine in R2, vectors published | **Freeze** | |
| 7 | App: the rest | Bands, settings, self-test entry, a11y, swipe | — | |
| 8 | Launch | Public site | — | |
| 9 | Deep links (maybe) | `&p=` links with a loading bar; very low priority | — | |
| 10 | Rolling context | Documents past 4,096 tokens, every `v1` address unchanged | — | |

## 2. Engine core

Builds on Phase 1's crates ([spec/engine.md](spec/engine.md)), following [spec/coder.md](spec/coder.md),
[spec/editions.md](spec/editions.md) and [spec/model.md](spec/model.md).

- [x] **Clean up the spike's code first,** before building on it: `trace` kept as a validation
  tool behind `Engine::step_traced`, `LIKELY_VERBOSE` and `Engine::allocated` gone, the FFN's own
  buffer, the f32 reference path's scratch allocated once, a `Forward` trait for both paths
  instead of the CLI's `Model` enum, `.npy` reference files instead of ad hoc formats; tests for
  what the spike only checked by hand (SIMD vs scalar kernels under wasmtime, the `likely`
  commands that need no model); `dexp` pinned by golden values from `coder.js`; crates where
  they're as good (`lexopt`; `half` and `npyz` checked and declined, with the rest:
  [0025](decisions/0025-own-code-vs-crates.md)); CI
  for build, lints and tests (`.github/workflows/engine.yml`).
- [ ] **R2 upload** (moved here from Phase 2.5, so CI tests the file the app will serve): our
  135M Q8_0 GGUF to a public R2 bucket under a hash-named key, with the model's license next to
  it, and the source safetensors to a private R2 archive; `tools/weights.py` fetches from R2,
  every hash still checked.
  - [x] **The buckets:** `tools/cloudflare.py` ([spec/hosting.md#r2](spec/hosting.md#r2)), an idempotent
    setup run by hand: `likely-editions` public on r2.dev, `likely-sources` private, each with
    an indefinite lock on all of it.
  - [x] **Run it** on the real account (2026-12-06): both buckets created and locked (at first
    on `editions/` and `sources/` prefixes, redundant in buckets named for them: the first upload
    was deleted and redone at the root, under whole-bucket locks; then once more, to add each
    object's descriptive metadata, which a lock won't let change in place).
  - [x] **`weights.py upload`** over the S3 API (boto3, multipart), skipping keys already there,
    with a token scoped to object writes, and **`weights.py download`**, standard library only.
    The record marks what's published (`publish = true`); R2's URL and keys stay out of the repo
    ([0029](decisions/0029-r2-url-out-of-repo.md)).
  - [x] **Run the upload** (2026-12-06): the 135M Q8_0 GGUF and its license public, the 135M
    source's 9 files archived; a second run skips all 11. `download` from r2.dev gives the
    pinned hash, served with the right type and an immutable `Cache-Control`. A delete and an
    overwrite with the upload token are refused (`ObjectLockedByBucketPolicy`).
  - [ ] **The URL as a CI variable** (`LIKELY_R2_URL`, `vars.LIKELY_R2_URL`), with the drift check below.

  Without the Worker (2.5), CI reads the bucket's `r2.dev` URL
  (rate-limited, fine with CI's cache). ggml-org's file has the same tensors, but its metadata
  differs (`tokenizer.ggml.clean_spaces`, `general.basename`), which matters for the tokenizer
  and round-trip tests below; it stays in the edition record as a cross-check only.
- [ ] **Drift check in CI** (a job added to `.github/workflows/engine.yml`), with the real-model
  tests on the same cached GGUF: what it checks is in
  [spec/validation.md#tests](spec/validation.md#tests). Optional: a 4,096-step run weekly or by
  hand, and a macOS ARM runner.
- [x] **Numerics:** the coder's f64 `exp` (port of `coder.js`'s `dexp`) next to Phase 1's kernels;
  fixed reduction order, no FMA or relaxed SIMD, no per-CPU code paths.
- [x] **GGUF loader:** Phase 1's own parser is kept; the crates checked need `std`, copy, or
  bring heavy dependencies ([0025](decisions/0025-own-code-vs-crates.md)).
- [ ] **Batched prefill** for find, safe by construction ([spec/editions.md](spec/editions.md#determinism-rules)):
  matrix multiplies reuse each weight row across the batch, each dot product still `dot_row`'s
  (SIMD included). **Test:** batched logits equal one-token steps bit for bit, at batch sizes 1,
  2, odd and full, and across a batch boundary. **Measure:** ms/token against batch size, to pick
  the batch size within the scratch budget ([spec/engine.md#memory](spec/engine.md#memory)).
- [ ] **Streaming load:** the GGUF streamed into pre-allocated memory, hashed with a streaming
  SHA-256 on the way.
- [x] **Tokenizer** from the GGUF metadata ([spec/model.md#tokenizer](spec/model.md#tokenizer)): a hand-written
  pre-tokenizer, and Unicode tables from our own script. Its vectors come from HF `tokenizers`
  and need the real GGUF, since the tiny test model can't carry the 49k vocabulary. Found on the
  way: some bytes have no token, and find drops them as HF does ([0017](decisions/0017-own-tokenizer.md)).
- [x] **Coder:** a port of `coder.js`'s algorithm with `num-bigint`, tested without the model,
  against `coder.js` on synthetic frequency tables ([spec/coder.md](spec/coder.md)).
  - [x] **Reviewed:** the coder must be consistent with itself, not with the POC; it keeps the
    POC's algorithm since nothing in it needs changing ([0006](decisions/0006-exact-bigint-coder.md)).
- [x] **API and native CLI** ([spec/engine.md#api](spec/engine.md#api)): one `Model` trait over both paths,
  decoders and encoders that own their state, the document rules in the engine, `likely decode`
  and `likely encode`; tested on the tiny model. The real model's test vectors, which the CLI generates, are left to *Tests* (below).
- [x] **Tiny test model in the repo,** written as a GGUF with `gguf-py` by a script
  (`tools/tiny.py`, 81 KB), with llama.cpp's logits on it. With it, tests for the `likely`
  commands that run a model: `logits`, `ppl`, `bench`, `fingerprint`, `trace`; and the engine's
  forward pass against llama.cpp and a golden fingerprint, natively and in WASM
  ([spec/validation.md](spec/validation.md)). `bench` fed token ids up to 1,000 whatever the vocabulary; it now stays in it.
- [ ] **Tests:** everything in [spec/validation.md#tests](spec/validation.md#tests), up to the
  browsers (Phase 3).

## 2.5. Cloudflare skeleton

Not needed by anything before it: phases 0.5–2 run locally, and Phase 3's checks use a local
server. Done here, before the browser phases, so hosting surprises show up before the app depends
on them.

- [ ] A Worker with static assets, an R2 bucket bound to it, a `/w/…` route serving R2 from the same
  origin, COOP/COEP on every response.
- [ ] Deploy a hello-world page, and serve the GGUF already in R2 (uploaded in Phase 2), to check headers,
  range requests, caching, `Content-Length`, and that
  it's served uncompressed.

## 3. WASM and worker

- [ ] `wasm32` build with SIMD128; threads optional, splitting matmuls by output row.
- [ ] **The worker** and its protocol ([spec/engine.md#worker](spec/engine.md#worker)), on the `wasm-bindgen` build of the
  engine without the `validation` feature ([spec/engine.md#api](spec/engine.md#api)).
- [ ] **Memory** as in [spec/engine.md#memory](spec/engine.md#memory): one KV slot, retrieved text kept, everything allocated
  once at load, the download streamed into it; a device that can't afford it fails on the boot
  screen.
- [ ] **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand: Playwright's WebKit is a useful extra, but it isn't
  Safari.

## 4. Bare app (no CSS)

The whole loop, unstyled: plain HTML elements, browser defaults, no `crt.css`. The point is to
prove the engine, the worker, the hosting and the app logic together before any design work.

- [ ] **App scaffold** (moved here from Phase 0, since nothing needs it earlier): `app/` with
  TypeScript + Vite, `wasm-bindgen` output wired in, one build script (WASM, then the app),
  Vitest and Playwright.
- [ ] Served from Cloudflare (`wrangler dev`, then a real deploy): app from static assets, weights and
  engine `.wasm` from R2 through the Worker, with COOP/COEP.
- [ ] Load: download with progress, Cache API, hash check; a load error shown as text.
- [ ] Open an address, a random document, find a text and open its address; Prev / Next / Stop;
  end-of-text, and the token limit; self-test with fingerprints.
- [ ] Pages and URL as in [spec/library.md](spec/library.md#pages-and-navigation): no page in the URL,
  back/forward, keyboard keys, cuts on characters. Prefetch waits for Phase 5. The URL carries a
  development edition tag (`e=dev`); Phase 6 makes it `v1`.
- [ ] **How many KV slots the app holds:** one decoder, and an encoder only for a find, or both
  at once, over the memory budget ([spec/engine.md#memory](spec/engine.md#memory)).
- [ ] Per-token bits available to the page (a plain number or `title` is enough here).
- [ ] **App logic separate from the DOM:** a state machine (states as in [ui/README.md](ui/README.md)) plus a thin
  view. Phase 5 swaps the view; the logic, tested with Vitest, stays.

**Done when:** on the deployed site, in Chrome, Firefox and Safari, a shared link opens the same document with the same self-test fingerprint, and find → open
round-trips.

## 5. App: design

Build on `ui/crt.css` and `ui/crt-layout.js` (ported to TS); match
`ui/reference.html`. A new view over the bare app's state machine.

- [ ] Boot screen with the real download meter.
- [ ] States `home`, `loading`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `selftest`, `error`, with surprisal shading from real per-token bits (tune the 14-bit ceiling
  here).
- [ ] Layout modes (desktop, stacked, mobile), touch bar.
- [ ] **Prefetch the next page in the background,** one page ahead only, while the reader reads the
  current one.
- [ ] Error state inside the normal UI (a decode failing after load): needs a small design pass.
- [ ] Unsupported-edition warning: needs a small design pass (likely the status line or a line above
  the page).

## 6. Edition freeze (`v1`)

- [ ] Lock the `v1` edition record ([spec/editions.md](spec/editions.md#what-an-edition-is)), with the 4,096 cap.
  The app shows the edition.
- [ ] Upload the edition's weights and engine `.wasm` to R2 under immutable, hash-named keys
  (`v1/…`).
- [ ] The URL's edition goes from `dev` to `v1`, and the unsupported-edition fallback and warning go
  in.
- [ ] Publish the test vectors and the native CLI, so anyone can check an address offline.

## 7. App: the rest

The "not designed yet" list in [ui/README.md](ui/README.md#not-designed-yet), each a short design round then build:

- [ ] Bands: live bits-per-token instrument, document stats, the address on paper tape, about text.
- [ ] Settings screen (phosphor, font, effects) and where self-test lives.
- [ ] Swipe to turn pages on phones; focus order and screen-reader labels.
- [ ] Bundle the fonts (no Google Fonts at runtime).

## 8. Launch

- [ ] Custom domain on the Cloudflare Worker (name: *The Likely Library* for now, may change).
- [ ] A service worker for offline use after the first visit.
- [ ] A short about/how-it-works page.
- [ ] Check Rocket Loader and similar optimisations are off.
- [ ] Check the notices are complete: `THIRD_PARTY_NOTICES` matches what actually ships (regenerate
  the crate list, fonts, ggml if ported), the model license sits next to the weights in R2, and
  the about band credits the model.
- [ ] Then: share addresses.

## 9. Deep links (maybe; very low priority)

Rejected for `v1` ([0004](decisions/0004-pages-and-url.md)): a deep page means decoding every page
before it first. Possibly added after launch if that wait can be made bearable.

- [ ] `&p=<page>` in the URL, within the 4,096-token cap; opening one decodes up to page p behind
  a loading bar (pages done, time left), cancellable, and if the document ends earlier it shows
  the last page. Needs a design pass for the loading screen.

## 10. Rolling context (after launch)

Documents that reach the 4,096 cap continue instead of stopping, and find takes texts of any
length. Moved here from Phase 1b, since it keeps `v1`'s pages. The design, and what changes at the
cap: [spec/library.md#rolling-context](spec/library.md#rolling-context),
[spec/engine.md#rolling-kv-cache](spec/engine.md#rolling-kv-cache).

- [ ] Build the rolling KV cache with an attention sink, and the sink re-rotation with our own
  `sin`/`cos`. The engine's numerics up to the cap stay exactly `v1`'s.
- [ ] **Measure:** perplexity on long texts at W = 4,096 vs full context (texts up to 8,192 tokens,
  the trained context), and ms/token at steady state (for information, not a gate).
- [ ] **Check compatibility:** `v1`'s test vectors and fingerprints still pass, and a document's
  first 4,096 tokens match `v1`'s.
- [ ] **Edition:** W and the sink rule join it. **Decide first:** rolling context inside `v1`, or
  a new edition that declares `v1` compatible (no warning, URL kept), and add that case to
  [spec/editions.md](spec/editions.md) with an ADR.
- [ ] **App:** the `limit` state goes; page labels without a total; tests past W on the tiny test model; `reference.html` and
  `ui/README.md` updated.

## Open questions

**Later, once everything else is done:**

- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?
