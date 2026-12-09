# The Likely Library: implementation roadmap

From the POC to the real app. The POC settled what the library *is* (the mapping, determinism rules,
paging) and how it *looks* ([ui/](ui/README.md)). What's left is a new engine, the app on top of it, and a
first edition that never changes once published.

This file is the plan and its status: phases, tasks, gates and open questions, and the index of
[tasks/](tasks/TEMPLATE.md). Every item will be a task file there, listed here with a short
description (until [the docs restructure](tasks/docs-restructure.md) converts them, the items
below are still checklists). How things work is in the code (and, until then, [spec/](spec/README.md)), why in
[decisions/](decisions/README.md), finished phases in [records/phases.md](records/phases.md).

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

- [x] **The spike's code cleaned up** before building on it, with tests for what it only checked
  by hand, crates where they're as good ([0025](decisions/0025-own-code-vs-crates.md)), and CI
  for build, lints and tests ([engine.yml](../.github/workflows/engine.yml)).
- [x] **R2 upload** (moved here from Phase 2.5, so CI tests the file the app will serve):
  [spec/hosting.md#r2](spec/hosting.md#r2).
  - [x] **The buckets** set up with `tools/cloudflare.py` on the real account (2026-12-06).
  - [x] **`weights.py upload` and `download`,** run (2026-12-06): a second run skips all 11 files,
    and a delete or an overwrite with the upload token is refused.
  - [x] **The URL as a CI variable** (`LIKELY_R2_URL`, set 2026-12-08). Until the Worker (2.5), CI
    reads the bucket's r2.dev URL. ggml-org's file stays a cross-check only
    ([0015](decisions/0015-gguf-built-by-us.md)).
- [x] **Drift check in CI,** in the `check` job's test steps
  ([0033](decisions/0033-drift-check-in-test-steps.md)): what it runs is in
  [spec/validation.md#tests](spec/validation.md#tests).
- [x] **Numerics:** [spec/editions.md#determinism-rules](spec/editions.md#determinism-rules), and
  the coder's f64 `exp` ported from `coder.js`.
- [x] **GGUF loader:** Phase 1's own parser kept ([0025](decisions/0025-own-code-vs-crates.md)).
- [x] **Batched prefill** for find: [spec/engine.md#forward-pass](spec/engine.md#forward-pass),
  [0010](decisions/0010-batching-safe.md); 16 tokens per batch, from
  [records/batched-prefill.md](records/batched-prefill.md).
- [x] **Streaming load:** [spec/model.md#gguf](spec/model.md#gguf),
  [0036](decisions/0036-load-caller-buffer.md).
- [x] **Tokenizer:** [spec/model.md#tokenizer](spec/model.md#tokenizer),
  [0017](decisions/0017-own-tokenizer.md).
- [x] **Coder:** [spec/coder.md](spec/coder.md), reviewed and kept as the POC's algorithm
  ([0006](decisions/0006-exact-bigint-coder.md)).
- [x] **API and native CLI:** [spec/engine.md#api](spec/engine.md#api). The real model's test
  vectors, which the CLI generates, are left to *Tests* (below).
- [x] **Tiny test model** and the tests that run it: [spec/validation.md#tiny-test-model](spec/validation.md#tiny-test-model).
- [x] **No `unsafe` in `likely-engine`** (nor in `likely-cli`), `#![forbid(unsafe_code)]` in
  both: [0035](decisions/0035-no-unsafe-engine.md), no loss in
  [records/no-unsafe.md](records/no-unsafe.md). `likely-wasm`'s goes with its raw exports
  (Phase 3).
- [x] **No threads:** one thread natively too, no `Parallel`, rayon or `--threads`
  ([0037](decisions/0037-one-thread.md)); the rule that threads split by output row only stays
  ([spec/editions.md#determinism-rules](spec/editions.md#determinism-rules)).
- [x] **The f16 table as `[f32; 65536]`,** a static built at compile time
  ([0038](decisions/0038-f16-table-static.md)):
  [spec/engine.md#kernels-and-operation-order](spec/engine.md#kernels-and-operation-order).
- [x] **Tests:** everything in [spec/validation.md#tests](spec/validation.md#tests), up to the
  browsers (Phase 3). The spike's criteria and the logit fingerprints in a crate of their own,
  `likely-engine-validation`, where the CLI's comparison code moved; the `validation` feature only
  gates ([0039](decisions/0039-validation-crate.md)).
- [ ] **Final review of the engine,** focused on its APIs (the engine's, the validation crate's,
  the CLI's) and on validation: what's tested where, and what's still missing before Phase 3
  builds on it.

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

- [ ] `wasm32` build with SIMD128, one thread ([0037](decisions/0037-one-thread.md)).
- [ ] **The worker** and its protocol ([spec/engine.md#worker](spec/engine.md#worker)), on the `wasm-bindgen` build of the
  engine without the `validation` feature ([spec/engine.md#api](spec/engine.md#api)).
- [ ] **The WASM API finalized:** `likely-wasm`'s raw `extern "C"` exports (the spike's, for the
  bench page and `engine/web/run.js`) replaced or retired. **Decide first:** who owns the
  weights' buffer (today it's leaked, so a load that fails to parse keeps it and leaves the
  instance able to load again: a terminal failed state, freeing it on failure, or a model that
  owns its bytes); whether a failed load retries in the same instance or a new one; and whether
  the bench page and `run.js` move to a `validation` build of the `wasm-bindgen` API or go.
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

## Outside the phases

- [ ] [docs-restructure.md](tasks/docs-restructure.md): `spec/` out, proposed ADRs into task
  files, the roadmap an index ([0040](decisions/0040-docs-code-adrs-tasks.md)).

New task files copy [TEMPLATE.md](tasks/TEMPLATE.md).

## Open questions

**Later, once everything else is done:**

- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?
