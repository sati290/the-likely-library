# Roadmap

The plan and its status: phases, gates and open questions. Each phase's section is its brief: intent,
rough scope and open questions, with detail fading with distance. When a phase starts, its brief
moves into a spec folder in [specs/](specs/README.md) and the section keeps only a link. Finished phases keep one line here; their work is in git and their evidence in
[research/](research/README.md). The principles that shape the plan:
[architecture.md](architecture.md#principles).

## Phases at a glance

| # | Phase | Ends with | Gate | |
|---|---|---|---|---|
| 0 | Decisions and setup | Licenses, engine workspace, weights source | — | ✅ |
| 0.5 | [Model and quantization](research/model-choice.md) | Model + GGUF chosen with llama.cpp's tools: 135M Q8_0, context 4,096 | **Choice made** | ✅ |
| 1 | [Engine spike](research/engine-spike.md) | Go / no-go on our own Rust engine: **go** | **Go/no-go** | ✅ |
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

Built: the engine, validation crate and CLI ([architecture.md#components](architecture.md#components)),
with the drift check in CI and the dev edition's GGUF in R2.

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
- [ ] **The worker** on the `wasm-bindgen` build of the engine without the `validation` feature,
  with a pull-based protocol: `load` (progress), `open(addr)`, `next` (streams `{bytes, bits}` per
  token), `stop`, `find(text)`, `selftest`. The UI thread never blocks.
- [ ] **The WASM API finalized:** `likely-wasm`'s raw `extern "C"` exports (the spike's, for the
  bench page and `engine/web/run.js`) replaced or retired. **Decide first:** who owns the
  weights' buffer (today it's leaked, so a load that fails to parse keeps it and leaves the
  instance able to load again: a terminal failed state, freeing it on failure, or a model that
  owns its bytes); whether a failed load retries in the same instance or a new one; and whether
  the bench page and `run.js` move to a `validation` build of the `wasm-bindgen` API or go.
- [ ] **Memory** as in [0026](decisions/0026-memory-budget.md): one KV slot, retrieved text kept, everything allocated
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
- [ ] Load: download with progress, Cache API, the weights' hash checked against the edition
  record; a load error shown as text.
- [ ] Open an address, a random document (2,048 bits from `crypto.getRandomValues`, a 410-character
  address), find a text and open its address; Prev / Next / Stop; end-of-text, and the token
  limit; self-test with fingerprints. Text decoded from the byte stream with a streaming
  `TextDecoder`.
- [ ] Pages and URL as in [0004](decisions/0004-pages-and-url.md) and [0005](decisions/0005-prefetch-one-page.md):
  the URL is `#e=<edition>&a=<address>`, no page, so shared links and reloads open page 1; pages are
  presentation only (page size changes no address), cut on characters; back/forward and keyboard
  keys. Prefetch waits for Phase 5. The URL carries a development edition tag (`e=dev`); Phase 6
  makes it `v1`.
- [ ] **How many KV slots the app holds:** one decoder, and an encoder only for a find, or both
  at once, over the memory budget ([0026](decisions/0026-memory-budget.md)).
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

- [ ] Lock the `v1` edition record ([architecture.md#editions](architecture.md#editions)), with the 4,096 cap.
  The app shows the edition.
- [ ] Upload the edition's weights and engine `.wasm` to R2 under immutable, hash-named keys
  (`v1/…`).
- [ ] The URL's edition goes from `dev` to `v1`, and the unsupported-edition fallback and warning go
  in: an unsupported edition opens the address in the current one with a warning that the page
  differs from what was shared, and the URL switches to the current edition.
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
cap: [0032](decisions/0032-rolling-context.md).

- [ ] Build the rolling KV cache with an attention sink, and the sink re-rotation with our own
  `sin`/`cos`. The engine's numerics up to the cap stay exactly `v1`'s.
- [ ] **Measure:** perplexity on long texts at W = 4,096 vs full context (texts up to 8,192 tokens,
  the trained context), and ms/token at steady state (for information, not a gate).
- [ ] **Check compatibility:** `v1`'s test vectors and fingerprints still pass, and a document's
  first 4,096 tokens match `v1`'s.
- [ ] **Edition:** W and the sink rule join it. **Decide first:** rolling context inside `v1`, or
  a new edition that declares `v1` compatible (no warning, URL kept), and add that case to
  [architecture.md#editions](architecture.md#editions) with an ADR.
- [ ] **App:** the `limit` state goes; page labels without a total; tests past W on the tiny test model; `reference.html` and
  `ui/README.md` updated.

## Open questions

**Later, once everything else is done:**

- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?
