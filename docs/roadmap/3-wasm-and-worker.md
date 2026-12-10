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
- [ ] **The worker** on the `wasm-bindgen` build of the engine (`tools/engine.py`),
  with a pull-based protocol: `load` (progress), `open(addr)`, `next` (streams `{bytes, bits}` per
  token), `stop`, `find(text)`. The UI thread never blocks. The self-test comes at the end of
  Phase 4 ([4-bare-app.md](4-bare-app.md)).
- [ ] **The WASM API finalized:** `likely-wasm`'s raw `extern "C"` exports (the spike's) replaced
  by the `wasm-bindgen` API (its `raw` feature deleted, and the placeholder `engineVersion`), and
  their only users, the bench page and the Deno runner
  (`engine/web/`), deleted rather than ported, along with their sections in
  [engine/README.md](../../engine/README.md).
- [ ] **Memory** ([0049](../decisions/0049-find-slot-on-demand.md)): the model and the decoder
  allocated at load, the download streamed into it; find's encoder made on the first find and
  kept; retrieved text kept. A device that can't afford the decoder fails on the boot screen; one
  that can't afford find's slot fails the find with a message and keeps the open document (see
  To decide).
- [ ] **A failed load starts a new instance** ([0042](../decisions/0042-failed-load-new-instance.md)).
- [ ] **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand: Playwright's WebKit is a useful extra, but it isn't Safari.
  Playwright runs Chromium only so far: Firefox comes in with this check.

## To decide

- **A failed allocation for find's slot:** in WASM, Rust aborts when the allocator can't grow
  memory, and the trap leaves the instance unusable, which would lose the open document too. One
  option: the worker grows the `WebAssembly.Memory` by the slot's size before making the encoder,
  since a failed `grow` throws a `RangeError` instead of trapping. The other: the engine allocates
  the slot fallibly.
