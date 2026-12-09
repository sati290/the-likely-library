# 0037. One thread, natively too

Status: accepted (2026-12-08) · Topic: engine · Supersedes: [0020](0020-wasm-single-thread.md) · Superseded by: —

**Decision:** the engine runs on one thread everywhere, natively as in WASM: no `Parallel`, no
job lists, no `rayon` in the CLI and no `--threads`. The kernels are plain loops. The determinism
rule stays: threads, if they come back, split work by output row (or attention head) only
([architecture.md#determinism](../architecture.md#determinism)), so the bits don't
change.

**Why:**
- The app is one thread: WASM threads need an unstable build for every edition (0020's reasons,
  which stand).
- Native threads only sped up offline tools (`ppl`, `bench`, the CLI's checks), by 1.5–2×.
- `Parallel`'s job lists allocated a small `Vec` on every matmul and attention call, against
  "allocated once at load" ([the memory budget](../roadmap.md#3-wasm-and-worker)), and its thread
  variants doubled the tests that check them. Without them the attention scratch is one head's
  scores (`max_ctx` floats), not every head's.
- One-thread speed is unchanged.

**Rejected:**
- Keeping `Parallel` with job lists built once per state: code and tests to keep for offline
  speed only.
- Threads in the WASM build: [0020](0020-wasm-single-thread.md).

**Evidence:** native 4-thread figures in [research/no-unsafe.md#native-4-threads](../research/no-unsafe.md#native-4-threads)
and [research/batched-prefill.md](../research/batched-prefill.md); one thread in
[research/engine-spike.md](../research/engine-spike.md).
