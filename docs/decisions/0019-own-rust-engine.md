# 0019. Our own Rust engine

Status: accepted (2026-12-05) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** our own forward pass in Rust (about `llama2.c`'s `runq.c` in size), compiled natively
and to WASM, with quantization, coder and tokenizer in the same crate. The Phase 1 spike said go.

**Why:**
- The numerics are the library ([0009](0009-fixed-operation-order.md)), so every kernel's operation
  order has to be ours.
- A native build gives the same bits: a CLI for test vectors, bulk encoding and offline checks of
  any address.

**Rejected:**
- **llama.cpp/ggml built to WASM** (our own build, or wllama), same GGUF, full logits through a
  small C binding: kept as the fallback had the spike said no. Same in-memory KV cache, but we'd be
  pinning someone else's code paths.
- **ONNX Runtime Web:** keeps the KV copy that slowed the POC, determinism left to its kernels.
- **candle:** its matrix-multiply library picks kernels by itself; even as a GGUF loader alone it
  would pull in all of `candle-core`.
- **WebGPU engines:** results vary by GPU and driver.
- **Spike criterion "mean KL to llama.cpp's Q8_0 run at most a tenth of its KL to F32":** no engine
  meets it without copying ggml's exact float order. A last-bit difference eventually lands an
  activation on a Q8_0 rounding near-tie (on token 0, first in layer 3); one value then moves by a
  whole quantization step, and from there the two runs carry independent rounding noise, as far
  apart as each is from f32. Replaced by agreement up to the first differing rounding, and our
  quantization no worse than llama.cpp's against f32.
- **Expectation that ms/token stays flat with depth** (the spike's first go criterion): without the
  POC's KV copy that slowdown goes, but attention still reads every cached position, about as much
  work as the weights at 4,096. Replaced by ≤ 30 ms/token at 4,096, growing through attention only.

**Evidence:** [research/engine-spike.md](../research/engine-spike.md)
