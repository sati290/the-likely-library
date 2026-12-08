# 0020. WASM stays single-threaded

Status: accepted (2026-12-05) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the WASM build runs on one thread; threads are a native-only option.

**Why:**
- One thread meets the speed criterion.
- WASM threads need `+atomics,+bulk-memory` and a `core`/`alloc` rebuilt with them, which on our
  pinned stable toolchain means `-Zbuild-std` (nightly or `RUSTC_BOOTSTRAP`): an unstable build for
  every edition.
- The POC's 4 threads gave no real gain (48.6 vs 43.7 tok/s on page 1).

**Evidence:** [records/engine-spike.md](../records/engine-spike.md), [records/poc.md](../records/poc.md)
