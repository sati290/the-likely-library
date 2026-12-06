# The Likely Library: model and weights

Which model and weights the library uses, and why. Part of the design ([DESIGN.md](DESIGN.md));
the measurements behind the choice are in [MODEL-CHOICE.md](MODEL-CHOICE.md).

## Model and weights

- **SmolLM2 base** (not instruct: the library should hold general text, not assistant replies).
  English-only is accepted.
- **Chosen in Phase 0.5: SmolLM2-135M, Q8_0, context 4,096.** The measurements and their
  reading are in [MODEL-CHOICE.md](MODEL-CHOICE.md). Why:
  - **Size first:** this is a toy, and 135M Q8_0 fits a 145 MB download and the 200 MB memory
    budget (DESIGN-ENGINE.md, *Memory*).
  - **Q8_0:** as good as f32, where Q5_0 and Q4_0 lose measurably for little memory saved.
  - **One weight kernel** (the tied embedding is Q8_0 in every file), and the fastest candidate.
  - **Context 4,096:** shorter costs noticeably more per token; 8,192 (the trained context) would
    gain little for twice the KV cache.
  - **Rejected: 360M** (at Q8_0, Q5_0 or Q4_0, and at a shorter context). About 10% fewer bits
    per token, so shorter addresses, but about twice the download and memory: not worth it for a
    toy. It stays possible as a later edition.
  - **Rejected: Q5_0 and Q4_0 for 135M:** a small saving in size for a measurable loss, and a
    second kernel. Q5_0 wasn't in the plan: it joined once Q4_0 turned out that costly.

  Both are plain Llama (RMSNorm, RoPE, grouped-query attention, SwiGLU), vocab 49,152, trained
  context 8,192, input embedding tied to the output layer, head dim 64. 135M: 30 layers of width
  576, 9 heads / 3 KV heads; 360M: 32 layers of width 960, 15 / 5. 135M's full shape is in
  DESIGN-ENGINE.md, *Model shape*.
- **Tokenizer:** byte-level BPE (`gpt2` model, `smollm` pre-tokenizer), our own code in the
  engine (DESIGN-ENGINE.md, *Tokenizer*). Vocab and merges are read from the GGUF metadata: one file,
  one hash for weights and tokenizer. Token 0 is both BOS and EOS. HF `tokenizers` is the
  reference.
  - **Not every byte has a token.** SmolLM2's vocabulary lacks 21 byte values:
    - 0xc0, 0xc1 and 0xf5–0xff, which UTF-8 never uses;
    - 0xf1 and 0xf2, which start U+40000–U+BFFFF (planes 4–11, all unassigned);
    - six C0 controls: U+0004, U+0006, U+0013, U+0014, U+0016 and U+001D.

    No token holds them, so no document does either. Find drops them, as HF `tokenizers` and
    llama.cpp do: they aren't an interesting part of any text, and find then works on every
    input.
  - **Rejected: refusing such a text** and pointing at the first such character. It kept find
    exact, but made the worker protocol and the app carry an error for characters nobody types
    on purpose.
  - **Unicode tables:** the version the reference has, 16.0.0, so that find splits text as HF
    does (the 13 code points where even that differs: DESIGN-ENGINE.md, *Tokenizer*).
    - **Rejected: the latest Unicode (18.0.0).** It disagrees with HF on 17,467 code points
      (letters and numbers assigned since 16.0), so for those characters find would split text
      differently from the reference and no reference vectors could check them.
- **Weights: a standard GGUF with standard ggml types** (Q8_0, Q5_0 or Q4_0: int8, int5 or int4 in
  blocks of 32 with an fp16 scale). Either a published file pinned to its repo commit, or one made once with
  llama.cpp's converter and quantizer at a pinned version. No format or quantizer of our own: so
  llama.cpp can run our exact weights as a cross-check, the fallback engine loads the same file,
  and standard tools can inspect it.
  - Q5_0 and Q4_0 files keep the tied embedding at Q8_0, so the engine needs Q8_0 kernels in any
    case.
  - Edition 1 is Q8_0 throughout, weights and KV cache: neither costs measurably against f32
    and f16 (MODEL-CHOICE.md).
  - **K-quants don't help here** (checked in Phase 0.5): they need rows that are a multiple of
    256 values, and SmolLM2's hidden sizes (576, 960) aren't, so llama.cpp falls back to older
    types for most tensors. Our own Q4_K_M build from the F32 GGUF (same recipe) has 166 of 272
    tensors in Q5_0 for 135M (176 of 290 for 360M); K-types only on `ffn_down`, whose rows are
    1,536 or 2,560 wide. So it is in effect a Q5_0 file (105 MB for 135M, 271 MB for 360M) that
    would need five kernels (Q4_K, Q5_0, Q6_K, Q8_0 and f32), and it isn't a candidate.
  - A later edition can use another ggml type without restructuring: GGUF tensor types name the
    format. One engine build only implements its own edition's types.
- **Quantization scheme: ggml's, throughout:** activations are quantized to Q8_0 per row before each
  matrix multiply, as ggml does on CPU, so llama.cpp measures what the engine does and batch shape
  doesn't change the logits (DESIGN.md, *Determinism and editions*). KV cache in Q8_0. An
  f32 reference path exists natively, for checks only. The kernels: DESIGN-ENGINE.md.
  - **Rejected: llama.cpp's KV rotation.** From the `v1.1.1` we pin, llama.cpp multiplies Q, K
    and V by a 64 × 64 Hadamard matrix before a quantized KV cache (and the attention output
    back), to spread outliers before rounding; it was on in Phase 0.5's Q8_0-KV measurements.
    For SmolLM2-135M it changes nothing that matters: over 4 chunks per slice, with vs without,
    +0.0003 (wiki), +0.0015 (fiction), −0.0017 (code) bits/token. Not worth four 64 × 64
    multiplies per head per layer and a step outside ggml's plain scheme.
- **Every GGUF is made by us,** from HuggingFaceTB's base safetensors at a pinned commit, with
  llama.cpp at a pinned release: `convert_hf_to_gguf.py --outtype f32` (lossless from bf16, and
  the native f32 reference), then `llama-quantize` with the token embedding and output pinned to
  Q8_0. Same recipe for every candidate, so they differ only in model and type. The build is
  reproducible (same SHA-256 on a rebuild), and our 135M Q8_0's tensors are byte-identical to
  ggml-org's file.
  - **The converter's metadata is pinned in the record** (`--metadata`): `general.name`,
    `basename` and `size_label` per source, and the other fields it would guess from the source
    directory's name (organization, finetune, version) cleared. Found when a cache directory
    named `smollm2-135m@93efa2f` put `general.finetune = "135m@93efa2f"` into the file. Rebuilt
    from that same directory with the metadata pinned, every GGUF matches its earlier hash.
  - **Rejected: naming the source directory after the repo** (`SmolLM2-135M`) to steer the
    guess. It worked, but made the cache layout part of the GGUF's hash.
  - **Downloads use `huggingface_hub` with Xet, at a fixed 8 connections**
    (`HF_XET_FIXED_DOWNLOAD_CONCURRENCY`), telemetry off. Hugging Face's CDN sometimes throttled a
    single connection to ~35 KB/s, and Xet's adaptive concurrency then backed off to one
    connection (~34 KB/s); at a fixed 8 it held ~0.8 MB/s.
  - **Rejected: our own parallel range downloader** (8 MB chunks over 8 connections, resumable).
    It got up to ~7 MB/s once, but timings varied too much between runs to show it beats Xet, and
    an off-the-shelf client is less code to keep. Eight fixed ranges, before that, stalled on one
    slow connection.
  - **Rejected: caching file hashes** by size and modification time. It made an up-to-date build
    0.3 s instead of 1.9 s (2.7 GB of GGUFs, warm OS cache), not worth a state file and trusting
    timestamps over bytes.
  - **Rejected: published GGUFs as the source.** ggml-org's covers only 135M; the third-party
    360M files have sloppy metadata or no Q4_0, and a third party's file pins their recipe, not
    ours. ggml-org's 135M Q8_0 (made from the same commit) is kept as a cross-check only.
- **Weights are not in git** (90–400 MB per edition). The repo holds the **edition record**
  (`editions/<edition>.toml`): sources (repo, commit, SHA-256 per file), llama.cpp tag and commit,
  the commands, and each GGUF's SHA-256. One lazy command, `tools/weights.py build`, does the rest
  in the git-ignored `.cache/`. It always syncs the tools' Python environment first (a uv project
  in `tools/`, locked in `uv.lock`; quick when in sync), then, only for GGUFs that are missing or
  don't match their hash: llama.cpp at the pinned commit, the compiled tools, the sources, the
  GGUFs, every hash checked. From Phase 2.5, public R2 holds the canonical GGUF, with the model's
  license next to it, and a private R2 archive keeps the source safetensors.
  - **Rejected: an unlocked venv** (`uv pip install` of llama.cpp's own requirements file into
    `.cache/venv`). That file pins torch and transformers but leaves numpy, sentencepiece,
    protobuf, CMake and Ninja as ranges, so two machines could get different packages (only the
    GGUF hashes would catch it, after the build). The locked project costs copying the converter's
    pins by hand when an edition moves to a new llama.cpp.
