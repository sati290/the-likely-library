# 0009. Fixed operation order; no FMA, relaxed SIMD or split reductions

Status: accepted · Topic: editions · Supersedes: — · Superseded by: —

**Decision:** every float operation in the engine happens in one fixed order, natively and in
WASM, scalar or SIMD: no FMA contraction, no relaxed SIMD, no reductions split across threads, no
libraries that pick code paths per CPU, no libm on the coding path.

**Why:**
- The engine's exact arithmetic *is* the library: a different kernel, reduction order or library
  version gives different logits and re-addresses every document.
- Plain WASM float maths is deterministic across machines (IEEE-754, fixed SIMD128 semantics; only
  NaN bit patterns may vary, and none reach the coder), so avoiding those is enough.
- Threads stay safe when they split matrix multiplies by output row only.

**Rejected:**
- Copying ggml's exact float order (FMA, 8-lane AVX2 sums) to match llama.cpp bit for bit: it would
  break determinism across platforms.
