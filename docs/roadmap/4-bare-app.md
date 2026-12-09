# Phase 4: bare app (no CSS)

## Why

The whole loop, unstyled: plain HTML elements, browser defaults, no `crt.css`. The point is to
prove the engine, the worker, the hosting and the app logic together before any design work.

## Tasks

- [ ] **App scaffold** (moved here from Phase 0, since nothing needs it earlier): `app/` with
  TypeScript + Vite, `wasm-bindgen` output wired in, one build script (WASM, then the app), Vitest
  and Playwright. → The app in [architecture.md#components](../architecture.md#components), an
  ADR for the scaffold.
- [ ] Served from Cloudflare (`wrangler dev`, then a real deploy): app from static assets, weights
  and engine `.wasm` from R2 through the Worker, with COOP/COEP.
- [ ] Load: download with progress, Cache API, hash check; a load error shown as text.
- [ ] Open an address, a random document (2,048 random bits from `crypto.getRandomValues`, a
  410-character address), find a text and open its address; Prev / Next / Stop; end-of-text, and
  the token limit; self-test with fingerprints. A token can hold part of a UTF-8 character, so the
  byte stream goes through a streaming `TextDecoder`.
- [ ] **Pages and URL:** back/forward, keyboard keys, cuts on characters. Prefetch waits for
  Phase 5. The URL carries a development edition tag (`e=dev`); Phase 6 makes it `v1`. → The URL
  in [architecture.md#contracts](../architecture.md#contracts), an ADR for pages and the URL.
- [ ] **How many KV slots the app holds** (see To decide). → An ADR.
- [ ] Per-token bits available to the page (a plain number or `title` is enough here).
- [ ] **App logic separate from the DOM:** a state machine (states as in
  [ui/README.md](../ui/README.md)) plus a thin view. Phase 5 swaps the view; the logic, tested with
  Vitest, stays.

**Done when:** on the deployed site, in Chrome, Firefox and Safari, a shared link opens the same
document with the same self-test fingerprint, and find → open round-trips.

## To decide

- **Scaffold** (the plan so far):
  - No UI framework: a fixed grid with about ten states is plain TS modules and a small state
    machine. Vite handles module workers, `.wasm` and hashed filenames, and its dev server can send
    COOP/COEP.
  - No numerics in TypeScript: coder, `exp`, quantization and tokenizer stay in the engine and the
    app only moves bytes and shows them, so the TS toolchain and the browsers' maths (`Math.exp`
    may be approximated) can't affect any address.
- **Pages and URL** (the plan so far): pages of 256 tokens, presentation only, so page size changes
  no address; the URL is `#e=<edition>&a=<address>` with no page, so shared links and reloads open
  page 1.
  - Rejected for `v1`: deep links (`&p=<page>`). A page deep in a document can only be shown by
    decoding every page before it: page 8 (about 2,000 tokens) would spin the CPU for most of a
    minute. Maybe later ([9-deep-links.md](9-deep-links.md)).
- **KV slots:** one decoder, and an encoder only for a find, or both at once (a second slot, about
  245 MB), over the memory budget ([3-wasm-and-worker.md](3-wasm-and-worker.md)).
