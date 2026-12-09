# Phase 3: WASM and worker

## Why

The engine has to run in the browser, off the UI thread, and give the same bits there as natively:
the gate is **cross-browser identical**, since an address must open the same document everywhere.

## Tasks

- [x] `wasm32` build with SIMD128, one thread ([0037](../decisions/0037-one-thread.md)), and no
  scalar fallback ([0044](../decisions/0044-wasm-simd128-only.md)).
- [ ] **App scaffold** (moved here from Phase 4, since the worker needs it): `app/` with
  TypeScript + Vite, `wasm-bindgen` output wired in, one build script (WASM, then the app), Vitest
  and Playwright.
- [ ] **The worker** on the `wasm-bindgen` build of the engine without the `validation` feature,
  with a pull-based protocol: `load` (progress), `open(addr)`, `next` (streams `{bytes, bits}` per
  token), `stop`, `find(text)`, `selftest`. The UI thread never blocks.
- [ ] **The WASM API finalized:** `likely-wasm`'s raw `extern "C"` exports (the spike's) replaced
  by the `wasm-bindgen` API, and their only users, the bench page and the Deno runner
  (`engine/web/`), deleted rather than ported, along with their sections in
  [engine/README.md](../../engine/README.md).
- [ ] **Memory** ([0043](../decisions/0043-memory-200-to-300-mb.md)): one KV slot, retrieved text
  kept, everything allocated once at load, the download streamed into it; a device that can't
  afford it fails on the boot screen.
- [ ] **A failed load starts a new instance** ([0042](../decisions/0042-failed-load-new-instance.md)).
- [ ] **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand: Playwright's WebKit is a useful extra, but it isn't Safari.

## To decide

- **Scaffold** (the plan so far):
  - No UI framework: a fixed grid with about ten states is plain TS modules and a small state
    machine. Vite handles module workers, `.wasm` and hashed filenames, and its dev server can send
    COOP/COEP.
  - No numerics in TypeScript: coder, `exp`, quantization and tokenizer stay in the engine and the
    app only moves bytes and shows them, so the TS toolchain and the browsers' maths (`Math.exp`
    may be approximated) can't affect any address.

## Notes

- Phase 4 decides whether the app holds a second KV slot for find
  ([4-bare-app.md](4-bare-app.md)); the budget here assumes one.
