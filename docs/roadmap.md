# Roadmap

The plan and its status: phases, gates and open questions. A planned phase links its brief
([workflow](roadmap/README.md), [template](roadmap/TEMPLATE.md)); the others have bullets, or a
line. A finished phase keeps one line. The principles that shape the plan:
[architecture.md](architecture.md#principles).

**Numerics first:** since an edition freezes once its first address is shared, everything that
touches numerics comes first and is proved bit-identical everywhere before UI is built on it.

**The full loop works before any design:** an unstyled app runs the real engine from the real
hosting, end to end, before the CRT look is touched.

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
with the drift check in CI and the dev edition's GGUF in R2. Left: a final review of the APIs and of
validation before Phase 3 builds on them. Brief: [2-engine-review.md](roadmap/2-engine-review.md).

## 2.5. Cloudflare skeleton

A Worker with static assets and R2 on the same origin, COOP/COEP, serving the GGUF uncompressed with
range requests. Brief: [2.5-cloudflare-skeleton.md](roadmap/2.5-cloudflare-skeleton.md).

## 3. WASM and worker

The engine in a Web Worker on a `wasm-bindgen` API, in a fixed memory budget, checked identical
across native, Node and browsers in CI. Brief: [3-wasm-and-worker.md](roadmap/3-wasm-and-worker.md).

## 4. Bare app (no CSS)

The whole loop, unstyled and deployed: load, open, random, find, pages and URL, self-test, over a
state machine Phase 5 keeps. Brief: [4-bare-app.md](roadmap/4-bare-app.md).

## 5. App: design

The [ui/](ui/README.md) states as a new view over the bare app's state machine, with prefetch one
page ahead. Brief: [5-app-design.md](roadmap/5-app-design.md).

## 6. Edition freeze (`v1`)

The `v1` record locked, its files in R2 under immutable keys, the URL on `v1` with the
unsupported-edition fallback, vectors and CLI published. Brief: [6-edition-freeze.md](roadmap/6-edition-freeze.md).

## 7. App: the rest

What [ui/README.md](ui/README.md#not-designed-yet) hasn't designed yet: bands, settings, swipe,
accessibility, bundled fonts. Brief: [7-app-the-rest.md](roadmap/7-app-the-rest.md).

## 8. Launch

Domain, offline use, about page, notices, then sharing addresses. Brief: [8-launch.md](roadmap/8-launch.md).

## 9. Deep links (maybe; very low priority)

`&p=<page>` links that decode up to the page behind a loading bar, if that wait can be made
bearable. Brief: [9-deep-links.md](roadmap/9-deep-links.md).

## 10. Rolling context (after launch)

Documents past the 4,096 cap through a rolling KV cache with an attention sink, every `v1` address
unchanged. Brief: [10-rolling-context.md](roadmap/10-rolling-context.md).

## Open questions

**Later, once everything else is done:**

- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?
