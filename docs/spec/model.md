# Model, GGUF and tokenizer

The model and its shape, the GGUF file and how the engine reads it, the tokenizer, and the
pipeline that builds and publishes the weights.

## The model

**SmolLM2-135M base, Q8_0 weights and KV cache, context 4,096** (edition `dev`, to become `v1`).
English-only. Why: [0014](../decisions/0014-smollm2-135m-q8-0.md).

Plain Llama (RMSNorm, RoPE, grouped-query attention, SwiGLU), input embedding tied to the output
layer. The engine follows llama.cpp's conventions for these files: tensor names, metadata keys, and
Q/K weights already permuted by its converter for RoPE. The shape is read from the GGUF metadata
(`llama.*` keys), never hard-coded; the engine refuses a file whose architecture isn't `llama` or
whose tensor types it doesn't implement.

| Key | Value |
|---|---|
| `block_count` | 30 |
| `embedding_length` | 576 (18 Q8_0 blocks) |
| `feed_forward_length` | 1,536 |
| `attention.head_count` / `head_count_kv` | 9 / 3 (3 query heads per KV head) |
| `key_length` / `value_length` / `rope.dimension_count` | 64 |
| `rope.freq_base` | 100,000 |
| `attention.layer_norm_rms_epsilon` | 1e-5 (as f32: 9.999999747e-6) |
| `vocab_size` | 49,152 |
| `context_length` (trained) | 8,192 |

Tensors (Q8_0 file: 211 Q8_0, 61 F32): `token_embd.weight` (Q8_0, 576 × 49,152, also the output
layer: there is no `output.weight`), `output_norm.weight` (F32), and per layer `blk.N.`
`attn_norm`, `ffn_norm` (F32), `attn_q` (576 → 576), `attn_k`, `attn_v` (576 → 192),
`attn_output` (576 → 576), `ffn_gate`, `ffn_up` (576 → 1,536), `ffn_down` (1,536 → 576), all Q8_0.
The F32 file has the same tensors, all F32.

## Quantization scheme

ggml's, throughout. Weights in Q8_0 (int8 in blocks of 32 with an fp16 scale); activations
quantized to Q8_0 per row before each matrix multiply, as ggml does on CPU; KV cache in Q8_0; no KV
rotation. An F32 path exists natively, for checks only. The kernels:
[engine.md#kernels-and-operation-order](engine.md#kernels-and-operation-order). Why:
[0016](../decisions/0016-ggml-quantization-no-kv-rotation.md).

A later edition can use another ggml type without restructuring: GGUF tensor types name the
format. One engine build only implements its own edition's types; any type keeps the tied
embedding at Q8_0, so Q8_0 kernels are always needed.

## GGUF

- **Our own parser** (`gguf.rs`), zero-copy over one byte buffer: header, metadata, tensor infos,
  then tensors as slices into the buffer at `data_offset + offset` (alignment
  `general.alignment`, default 32). Nothing is copied, so the weights live once in memory. Native
  reads the file into one buffer; WASM gets the buffer written into its memory by JS. Why ours:
  [0025](../decisions/0025-own-code-vs-crates.md).
- GGUF v3 only. Tensor types: F32 and Q8_0 (the F32 file is native-only, for the F32 path).
- Q8_0 blocks are 34 bytes (fp16 scale `d`, then 32 × i8), so unaligned; read bytewise, and WASM
  loads need no alignment anyway.
- Metadata is 1.8 MB of the file, nearly all the tokenizer.
- **Streaming load** (`load.rs`, `Load` in [engine-api.md#api](engine-api.md#api)): one buffer of the
  file's length, allocated once by the caller (in WASM with `alloc_zeroed`, free on fresh pages);
  the bytes stream into it in chunks of any size, each hashed
  with SHA-256 (the `sha2` crate) as it lands; the parser runs once the buffer is full. Natively
  the CLI and the tests read the file straight into the buffer; in WASM, JS writes each chunk of
  the download into WASM memory. Why:
  [0036](../decisions/0036-load-caller-buffer.md).

## Tokenizer

`tokenizer.rs`: byte-level BPE as HF `tokenizers` does it for SmolLM2 (`tokenizer.json`: no
normalizer; pre-tokenizer `Digits(individual_digits)` then `ByteLevel`; BPE with no unknown token
and no byte fallback), and as llama.cpp does for `tokenizer.ggml.pre = smollm`. HF `tokenizers` is
the reference. Only find tokenizes. Why ours, on Unicode 16: [0017](../decisions/0017-own-tokenizer.md).

- **From the GGUF:** one file, one hash for weights and tokenizer. `tokenizer.ggml.model` must be
  `gpt2` and `.pre` `smollm`, otherwise the file is refused. Token 0 is both BOS and EOS.
  `tokenizer.ggml.tokens` (49,152, in GPT-2's byte-level text) and `tokenizer.ggml.merges`
  (48,900, `"left right"` by rank) are turned once into:
  - each token's bytes, concatenated;
  - a token per single byte;
  - the merges sorted by `(left id, right id)` → `(rank, merged id)`, for binary search.

  About 1.3 MB in all. A merge whose parts or result isn't a token is an error, and so is a token
  that isn't byte-level text.
- **GPT-2's byte map:** the bytes `!`…`~`, 0xa1…0xac and 0xae…0xff stand for the same code point;
  the other 68 stand for U+0100…U+0143, in byte order.
- **Pre-tokenizer:** every `\p{N}` code point is a piece of its own. Each stretch between them is
  then split by `'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+`. The
  split is written out by hand, after llama.cpp's `unicode_regex_split_custom_gpt2`. A stretch ends
  where a number was split off, so `\s+(?!\S)` takes a whole whitespace run before a digit, as HF
  does.
- **Unicode classes** come from `tokenizer/unicode.rs`, generated by `tools/unicode_tables.py` from
  **Unicode 16.0.0**'s `UnicodeData.txt` (letter: Lu Ll Lt Lm Lo; number: Nd Nl No) and
  `PropList.txt` (`White_Space`). The UCD files are pinned by SHA-256. The table is 1,610 runs of
  `start << 2 | class` (6.4 KB), searched by binary search. It differs from HF only on 13 digits
  new in Unicode 17 (U+11DE0–U+11DE9 and U+16FF4–U+16FF6), which HF's `Digits` (Rust's
  `char::is_numeric`) splits off and its regex doesn't know.
- **BPE,** per piece: one token per byte, then repeatedly merge the adjacent pair with the lowest
  rank, the leftmost on ties, until no pair has a merge. A heap of candidate merges over a linked
  list of symbols does this; entries made stale by an earlier merge are skipped.
- **Bytes no token has** are dropped, as HF does. SmolLM2's vocabulary lacks 21 byte values: 0xc0,
  0xc1 and 0xf5–0xff (never used by UTF-8); 0xf1 and 0xf2 (planes 4–11, unassigned); six C0
  controls (U+0004, U+0006, U+0013, U+0014, U+0016, U+001D). The pre-tokenizer still sees them,
  then BPE leaves them out of the piece before merging, so their neighbours in the piece can merge.
  llama.cpp drops them only after merging, so they keep their neighbours apart (`==`, U+0004,
  `==`: one token `====` in HF, two `==` in llama.cpp). `encode` returns whether any were dropped,
  for find's warning.
- **Decoding:** `token_bytes(id)` is the token's text with the byte map undone. A control token
  (ids 0–16, such as `<|endoftext|>`) gives its text; the decoder decides what token 0 does.
- **Special-token strings in a text are plain text:** `<|endoftext|>` typed into find is tokenized
  like any other text (HF: `encode_special_tokens`; llama.cpp: `parse_special` off).
- **Vectors:** [validation.md#tokenizer-vectors](validation.md#tokenizer-vectors).

## Weights pipeline

Weights are not in git. The repo holds the **edition record** (`editions/<edition>.toml`): sources
(repo, commit, SHA-256 per file), llama.cpp tag and commit, the commands, each GGUF's SHA-256, and
which GGUFs are published (`publish = true`). `tools/weights.py` does the rest in the git-ignored
`.cache/` (usage: `tools/README.md`). Why: [0015](../decisions/0015-gguf-built-by-us.md),
[0018](../decisions/0018-locked-env-and-downloads.md).

- **Every GGUF is made by us,** from HuggingFaceTB's base safetensors at a pinned commit, with
  llama.cpp at a pinned release: `convert_hf_to_gguf.py --outtype f32` (lossless from bf16, and the
  native F32 path's file), then `llama-quantize` with the token embedding and output pinned to
  Q8_0. Same recipe for every candidate. The build is reproducible (same SHA-256 on a rebuild),
  and our 135M Q8_0's tensors are byte-identical to ggml-org's file.
- **The converter's metadata is pinned in the record** (`--metadata`): `general.name`, `basename`
  and `size_label` per source, and the other fields it would guess from the source directory's
  name (organization, finetune, version) cleared.
- **`build`** always syncs the tools' Python environment first (a uv project in `tools/`, locked in
  `uv.lock`), then, only for GGUFs that are missing or don't match their hash: llama.cpp at the
  pinned commit, the compiled tools, the sources, the GGUFs, every hash checked.
- **Downloads** use `huggingface_hub` with Xet at a fixed 8 connections
  (`HF_XET_FIXED_DOWNLOAD_CONCURRENCY`), telemetry off.
- **R2:** public R2 holds the canonical GGUF, with the model's license next to it, and a private
  R2 archive keeps the source safetensors (`weights.py upload` / `download`;
  [hosting.md#r2](hosting.md#r2)).
