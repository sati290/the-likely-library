# 0021. KV cache in WASM memory, appended in place

Status: accepted · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the KV cache lives in the engine's memory, allocated once per slot, and each token's
K and V are written in place; attention only reads it.

**Why:**
- The POC's slowdown with depth was ONNX Runtime Web copying the whole cache from JS into WASM
  memory and back every token (a 142 MB copy took 14–18 ms; three of them explain most of the
  +50 ms at 3,072).

**Evidence:** [research/poc.md](../research/poc.md)
