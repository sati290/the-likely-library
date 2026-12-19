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
| 2 | [Engine core](architecture.md#components) | Native CLI that decodes and encodes, test vectors | Tests green natively | ✅ |
| 2.5 | [Cloudflare skeleton](architecture.md#hosting) | Worker + R2 serving the 145 MB GGUF with the right headers | — | ✅ |
| 3 | [WASM and worker](architecture.md#validation) | Engine in a Web Worker, bit-identical to native | **Cross-browser identical** | ✅ |
| 4 | [Bare app](../app/README.md) | Full loop in an unstyled page, deployed to Cloudflare | **Full loop works** | ✅ |
| 5 | App: design | The CRT look on the bare app's states, deployed from CI | — | ✅ |
| 6 | Edition freeze | `v1` record pinned, weights and engine in R2, the site on `v1` | **Freeze** | |
| 7 | App: the rest | Bands, settings, self-test entry, a11y, swipe | — | |
| 8 | Launch | Public site | — | |
| 9 | Deep links (maybe) | `&p=` links with a loading bar; very low priority | — | |
| 10 | Rolling context | Documents past 4,096 tokens, every `v1` address unchanged | — | |

## 6. Edition freeze (`v1`)

The `v1` record pinned, with the self-test's golden values, its files in R2 under immutable keys,
and the deployed site on `v1`. Brief: [6-edition-freeze.md](roadmap/6-edition-freeze.md).

## 7. App: the rest

What Phase 5 left undesigned: bands, settings, swipe, accessibility, the other fonts. Brief: [7-app-the-rest.md](roadmap/7-app-the-rest.md).

## 8. Launch

Security review, performance check and the final name; then domain, offline use, about page,
notices, then sharing addresses. Brief: [8-launch.md](roadmap/8-launch.md).

## 9. Deep links (maybe; very low priority)

`&p=<page>` links that decode up to the page behind a loading bar, if that wait can be made
bearable. Brief: [9-deep-links.md](roadmap/9-deep-links.md).

## 10. Rolling context (after launch)

Documents past the 4,096 cap through a rolling KV cache with an attention sink, every `v1` address
unchanged. Brief: [10-rolling-context.md](roadmap/10-rolling-context.md).

## Open questions

**Later, once everything else is done:**

- Other editions' links: `v1` is the only edition for the foreseeable future, so a link for another
  one goes home with a warning, as for the candidates' now. A fallback that opens the address in
  the current edition waits until a `v2` is considered.
- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?

**Safari:** never checked, since CI's WebKit isn't Safari; it's checked by hand before launch
([8-launch.md](roadmap/8-launch.md)).
