# 0010. Batching safe by construction

Status: accepted (2026-12-08) · Topic: editions · Supersedes: — · Superseded by: —

**Decision:** find runs batched, and the batch shape can't change the logits: activations are
quantized per row, and every other operation except attention works on one token. Find runs 16
tokens per forward pass.

**Why:**
- The POC's ONNX file quantized activations per batch, so a 5-token batch and 5 single steps
  differed by about 1.0 in a logit, forcing one token per call.
- With per-row quantization a batched matrix multiply only reuses each weight row, and attention
  reads the same quantized bytes a one-token step reads. A test checks it bit for bit.
- 16 tokens per batch makes find 1.6–3× faster in WASM; more gains under 5% and doesn't fit
  the scratch left by the memory budget ([roadmap, Phase 3](../roadmap.md#3-wasm-and-worker)).

**Rejected:**
- **Batched attention** (a batch's queries against the cache together): attention is the part
  that dominates near the cap, but a batched kernel would change the order of its sums or need
  its own proof of equality; token by token it reuses the one-token kernels unchanged.

**Evidence:** [research/poc.md](../research/poc.md),
[research/batched-prefill.md](../research/batched-prefill.md)
