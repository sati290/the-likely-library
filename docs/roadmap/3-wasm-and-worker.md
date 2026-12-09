# Phase 3: WASM and worker

## Why

The engine has to run in the browser, off the UI thread, and give the same bits there as natively:
the gate is **cross-browser identical**, since an address must open the same document everywhere.

## Tasks

- [ ] `wasm32` build with SIMD128, one thread ([0037](../decisions/0037-one-thread.md)).
- [ ] **The worker** on the `wasm-bindgen` build of the engine without the `validation` feature,
  with a pull-based protocol: `load` (progress), `open(addr)`, `next` (streams `{bytes, bits}` per
  token), `stop`, `find(text)`, `selftest`. The UI thread never blocks.
- [ ] **The WASM API finalized:** `likely-wasm`'s raw `extern "C"` exports (the spike's, for the
  bench page and `engine/web/run.js`) replaced or retired.
- [ ] **Memory:** one KV slot, retrieved text kept, everything allocated once at load, the download
  streamed into it; a device that can't afford it fails on the boot screen. Peak memory between
  200 and 300 MB, kept near the low end; no hard cap.
  - WASM memory never shrinks, so a fixed pool makes peak memory independent of what the reader does.
  - 135M Q8_0 takes 144.8 + 50.1 = 194.9 MB (weights, one KV slot at the full cap) before scratch:
    a one-token step needs under 1 MB, the encoder's batch of 16 3.67 MB
    ([research/batched-prefill.md](../research/batched-prefill.md)).
  - Holding the GGUF whole in a JS buffer first would add 145 MB at load, so it streams into place.
  - Rejected: caching other documents' decoder state, a full KV each for little gain. Retrieved
    text (tiny) is kept instead.
- [ ] **A failed load starts a new instance:** the worker drops the failed WASM instance and
  instantiates a fresh one to retry, since WASM memory never shrinks and a retry in place would
  keep the failed attempt's pages.
- [ ] **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand: Playwright's WebKit is a useful extra, but it isn't Safari.

## To decide

- **The bench page and `run.js`:** whether they move to a `validation` build of the `wasm-bindgen`
  API or go.

## Notes

- Phase 4 decides whether the app holds a second KV slot for find
  ([4-bare-app.md](4-bare-app.md)); the budget here assumes one.
