# 0020. WASM stays single-threaded

Status: superseded by [0037](0037-one-thread.md) · Topic: engine · Supersedes: — · Superseded by: [0037](0037-one-thread.md)

**Decision:** the WASM build runs on one thread; threads are a native-only option.

**Why:**
- One thread meets the speed criterion.
- WASM threads need `+atomics,+bulk-memory` and a `core`/`alloc` rebuilt with them, which on our
  pinned stable toolchain means `-Zbuild-std` (nightly or `RUSTC_BOOTSTRAP`): an unstable build for
  every edition.
- The POC's 4 threads gave no real gain (48.6 vs 43.7 tok/s on page 1).

**Evidence:** [research/engine-spike.md](../research/engine-spike.md), [research/poc.md](../research/poc.md)
