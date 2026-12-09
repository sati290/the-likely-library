# 0035. No `unsafe` in the engine

Status: accepted (2026-12-08) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** `likely-engine` and `likely-cli` are `#![forbid(unsafe_code)]`. `Parallel` hands
each job the `&mut` slices it writes, so threads need no shared pointer. The SIMD128 kernels load
and store through `bytemuck` (safe casts between byte arrays and `v128`). The load's buffer comes
from the caller ([0036](0036-load-caller-buffer.md)), so its zeroed allocation stays in
`likely-wasm`. Spec:
[engine.md#crates](../architecture.md#components), [engine.md#wasm-build](0035-no-unsafe-engine.md).

**Why:**
- Clippy in CI refuses any `unsafe` that comes back, so memory safety rests on the compiler, not
  on comments.
- No measurable cost. WASM with SIMD128 matches or beats the unsafe kernels, the native threaded
  run is unchanged
  ([research/no-unsafe.md](../research/no-unsafe.md)).
- `bytemuck` is a crate as good as our own code would be ([0025](0025-own-code-vs-crates.md)): no
  dependencies, `no_std`, and it only reinterprets bytes, so no bits of an edition depend on it.
  It builds for WASM only.
- The kernels' operations are unchanged: the same tests and golden fingerprints pass.

**Rejected:**
- **A head-major scratch buffer and a transpose after each parallel step** (so each job writes one
  contiguous range): a copy per step, and about 3 MB more for batched logits.
- **A lock per job (`spin::Mutex`) to hand out each job's slices:** a crate for what splitting the
  slices up front does without one.
- **`u8x16(b[0], …)` lane constructors instead of `bytemuck`:** they rely on LLVM folding 16
  lane inserts back into one load.
- **Keeping the SIMD loads `unsafe`:** the first safe version was 4–6% slower, but all of that came
  from reading the f16 scale as two byte loads. Reading the two bytes as one array fixed it.

**Evidence:** [research/no-unsafe.md](../research/no-unsafe.md).
