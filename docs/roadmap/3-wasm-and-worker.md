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
  ([0047](../decisions/0047-engine-wasm-and-glue-per-edition.md)); Vitest and Playwright
  (Chromium only so far).
- [ ] **The worker** on the `wasm-bindgen` build of the engine (`tools/engine.py`) without the
  `validation` feature,
  with a pull-based protocol: `load` (progress), `open(addr)`, `next` (streams `{bytes, bits}` per
  token), `stop`, `find(text)`, `selftest`. The UI thread never blocks.
- [ ] **The WASM API finalized:** `likely-wasm`'s raw `extern "C"` exports (the spike's) replaced
  by the `wasm-bindgen` API, `likely-wasm`'s `bindgen` feature and its placeholder
  `engineVersion` dropped, and the raw exports' only users, the bench page and the Deno runner
  (`engine/web/`), deleted rather than ported, along with their sections in
  [engine/README.md](../../engine/README.md).
- [ ] **Memory** ([0043](../decisions/0043-memory-200-to-300-mb.md)): one KV slot, retrieved text
  kept, everything allocated once at load, the download streamed into it; a device that can't
  afford it fails on the boot screen.
- [ ] **A failed load starts a new instance** ([0042](../decisions/0042-failed-load-new-instance.md)).
- [ ] **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand: Playwright's WebKit is a useful extra, but it isn't Safari.
  Playwright runs Chromium only so far: Firefox comes in with this check.

## To decide

Nothing open.

## Notes

- Phase 4 decides whether the app holds a second KV slot for find
  ([4-bare-app.md](4-bare-app.md)); the budget here assumes one.
