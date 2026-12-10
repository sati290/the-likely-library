# Phase 3: WASM and worker

## Why

The engine has to run in the browser, off the UI thread, and give the same bits there as natively:
the gate is **cross-browser identical**, since an address must open the same document everywhere.

## Tasks

- [x] `wasm32` build with SIMD128, one thread ([0037](../decisions/0037-one-thread.md)), and no
  scalar fallback ([0044](../decisions/0044-wasm-simd128-only.md)).
- [x] **App scaffold** (moved here from Phase 4, since the worker needs it): `app/` with
  TypeScript + Vite and no UI framework ([0045](../decisions/0045-app-typescript-vite.md)), on the
  Cloudflare Vite plugin ([0046](../decisions/0046-cloudflare-vite-plugin.md)); the engine built
  apart from the app by `tools/engine.py`, as an edition's `.wasm` and glue that the app imports
  from R2, typed by the generated `.d.ts`
  ([0047](../decisions/0047-engine-wasm-and-glue-per-edition.md)); Vitest and Playwright.
- [x] **The worker** on the `wasm-bindgen` build of the engine, with a pull-based protocol
  ([0051](../decisions/0051-worker-protocol.md)). The self-test comes at the end of Phase 4
  ([4-bare-app.md](4-bare-app.md)).
- [x] **The WASM API finalized:** `likely-wasm`'s raw exports and their bench page and Deno runner
  deleted; the `wasm-bindgen` API is the engine's one to one, its load a `write(chunk)` in the
  engine too ([0050](../decisions/0050-load-write-chunks.md)), checked in Node on the tiny model.
- [x] **Memory** ([0049](../decisions/0049-find-slot-on-demand.md),
  [0052](../decisions/0052-only-find-slot-fallible.md)): the model and the decoder allocated at
  load, the download streamed into it; find's encoder made on the first find and kept. A load short
  of memory fails as `Memory`; a find short of memory for its slot fails as `Memory` and keeps the
  open document; a trap fails every job as `Trap`. The error screen, for a failed load and for a
  trap, is Phase 4's ([4-bare-app.md](4-bare-app.md)).
- [x] **A failed load starts a new worker** ([0052](../decisions/0052-only-find-slot-fallible.md)):
  `EngineClient.spawn`, one per load attempt.
- [ ] **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand: Playwright's WebKit is a useful extra, but it isn't Safari.
  Playwright runs Chromium only so far: Firefox comes in with this check.
