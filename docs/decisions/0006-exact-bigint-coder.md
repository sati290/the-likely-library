# 0006. Exact bigint coder, keeping the POC's algorithm, not bound to `coder.js`

Status: accepted · Topic: coder · Supersedes: — · Superseded by: —

**Decision:** the coder keeps exact intervals in arbitrary-precision integers (`num-bigint`) and the
POC's algorithm and constants; the edition's test vectors define it, not the POC.

**Why:**
- Nothing in the POC's algorithm is slow or worth changing, and keeping it makes `coder.js` an
  independent test oracle for the port.
- Per token the coder costs about 1M flops (49k `exp`s) against about 270M for the forward pass.

**Rejected:**
- **Matching `coder.js` as a requirement.** POC addresses don't open the same documents anyway
  (another model, per-batch activation quantization), so compatibility preserves no library; it
  only gives a test oracle. If the coder ever needs to differ before `v1`, it may.
- **A fixed-width coder** (a 64-bit window with carry propagation instead of arbitrary-precision
  `low`): the same intervals without a bigint crate, but more intricate, and the bigint's cost is
  negligible: `low` grows to tens of kilobits at the cap (random pages cost up to about 9 bits per
  token, so about 38k bits; at most 24 bits per token, so about 98k bits).
