# 0024. A tiny test model in the repo

Status: accepted · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** an 81 KB GGUF with SmolLM2's structure, written by a script, with llama.cpp's logits
on it, so every change runs the forward pass against llama.cpp with no download.

**Rejected:**
- **SmolLM2's own tokenizer:** its 49,152 tokens and merges are 1.8 MB of metadata, and the
  embedding grows with them. A byte-level vocabulary of 300 still loads in llama.cpp; the
  tokenizer's tests use the real GGUF.
- **SmolLM2's head size (64) and 3:1 GQA:** about three times the size. Head size 32 and 2:1 still
  exercise GQA and every kernel; two Q8_0 blocks per head are covered by the real model.
- **numpy's random generators:** numpy doesn't promise their streams across versions. Python's
  `random.Random` does, for `random()`.
- **A golden fingerprint from llama.cpp:** its float order isn't ours, so its logits agree only to
  about 1e-6. The fingerprint is our engine's; llama.cpp's logits are checked to a tolerance.
- **An F32 copy for the F32 path:** that path only checks the engine, against the real model.
