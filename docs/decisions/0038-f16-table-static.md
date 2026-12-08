# 0038. The f16 table as a static, built at compile time

Status: accepted (2026-12-08) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the f16 → f32 table the kernels use for Q8_0 block scales is `f16::TABLE`, a
`static [f32; 65536]` built at compile time by the `const fn` `f16::to_f32`, not a table each
model builds at load and passes to every kernel.

**Why:**
- No parameter for it in the kernels and no field in the model, and nothing to build or allocate
  at load.
- A `u16` index into a 65,536-entry array needs no bounds check.
- Its cost is 256 KB in the engine binary: the `.wasm` goes from about 160 KB to 413 KB
  (119 KB gzipped), small next to the 145 MB of weights.

**Rejected:**
- Built on first use or set at load: a static written once needs a `Sync` cell, which `no_std`
  doesn't have without `unsafe` ([0035](0035-no-unsafe-engine.md)) or a crate such as
  `once_cell`, and a kernel run before it is set would have to check every time.
- One table per model, passed to each kernel (as before): a parameter through every kernel for
  data that never changes.

**Evidence:** native speed unchanged (`likely bench`, depths 16 and 1,024).
