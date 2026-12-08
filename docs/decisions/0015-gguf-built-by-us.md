# 0015. GGUFs built by us, standard ggml types, pinned metadata

Status: accepted · Topic: model · Supersedes: — · Superseded by: —

**Decision:** weights are a standard GGUF with standard ggml types, made by us from HuggingFaceTB's
safetensors with llama.cpp's converter and quantizer at pinned versions, with the converter's
metadata pinned in the edition record.

**Why:**
- **A standard format, no quantizer of our own:** llama.cpp can run our exact weights as a
  cross-check, a fallback engine would load the same file, and standard tools can inspect it.
- One file and one hash for weights and tokenizer.
- **Our own build:** the same recipe for every candidate, so they differ only in model and type,
  and the build is reproducible.
- **Pinned metadata:** the converter guesses fields from the source directory's name; a cache
  directory named `smollm2-135m@93efa2f` put `general.finetune = "135m@93efa2f"` into the file.

**Rejected:**
- **Published GGUFs as the source** (checked 2026-12): `ggml-org/SmolLM2-135M-GGUF` (BF16, Q8_0,
  Q4_K_M) covers only 135M; `QuantFactory/SmolLM2-{135M,360M}-GGUF` (third party, 2024) has sloppy
  metadata; `mradermacher/SmolLM2-{135M,360M}-GGUF` (third party, 2025) has no Q4_0. A third
  party's file pins their recipe, not ours. ggml-org's 135M Q8_0 is kept as a cross-check only: its
  tensors are the same, its metadata differs (`tokenizer.ggml.clean_spaces`, `general.basename`).
- **Naming the source directory after the repo** (`SmolLM2-135M`) to steer the guess: it worked,
  but made the cache layout part of the GGUF's hash.
