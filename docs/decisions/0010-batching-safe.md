# 0010. Batching safe by construction

Status: proposed · Topic: editions · Supersedes: — · Superseded by: —

**Decision:** find runs batched, and the batch shape can't change the logits: activations are
quantized per row, and every other operation except attention works on one token.

**Why:**
- The POC's ONNX file quantized activations per batch, so a 5-token batch and 5 single steps
  differed by about 1.0 in a logit, forcing one token per call.
- With per-row quantization a batched matrix multiply only reuses each weight row, and attention
  reads the same quantized bytes a one-token step reads. A test checks it bit for bit.

**Evidence:** [records/poc.md](../records/poc.md)
