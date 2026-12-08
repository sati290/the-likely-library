# 0016. ggml's quantization scheme, without KV rotation

Status: accepted · Topic: model · Supersedes: — · Superseded by: —

**Decision:** the engine adopts ggml's whole quantization scheme (Q8_0 weights, activations
quantized per row before each matrix multiply, Q8_0 KV cache), but not llama.cpp's KV rotation.

**Why:**
- llama.cpp then measures what the engine does (up to float summation order), so its tools could
  choose the model without a simulation of our own.
- Per-row activation quantization also keeps batch shape from changing the logits
  ([0010](0010-batching-safe.md)).

**Rejected:**
- **llama.cpp's KV rotation:** from the `v1.1.1` we pin, llama.cpp multiplies Q, K and V by a
  64 × 64 Hadamard matrix before a quantized KV cache (and the attention output back), to spread
  outliers before rounding. For SmolLM2-135M it changes nothing that matters: over 4 chunks per
  slice, with vs without, +0.0003 (wiki), +0.0015 (fiction), −0.0017 (code) bits/token. Not worth
  four 64 × 64 multiplies per head per layer and a step outside ggml's plain scheme.
- **A simulation of our own** to choose the model: llama.cpp's tools measure the same thing.
