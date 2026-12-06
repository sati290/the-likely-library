# The Likely Library: engine

The Rust engine (`engine/`): first the decisions, why it is our own, what it must do (API, worker
protocol, loading) and the memory budget, with the options rejected on the way; then how it
computes, down to the operation order. Part of the design ([DESIGN.md](DESIGN.md)), which says what
the engine must guarantee for the library (*Coder*, *Determinism and editions*); the model it runs
is in [DESIGN-MODEL.md](DESIGN-MODEL.md). The plan and its status are in [ROADMAP.md](ROADMAP.md).

**Status:** Phase 1 (engine spike) done, except the Firefox check ([ENGINE-SPIKE.md](ENGINE-SPIKE.md)).
Its open choices are settled below. Rejected ideas go next to their decision; crates checked and
not used, in *Our own code, and why*.

## Decisions

Our own forward pass in Rust, compiled natively and to WASM: about `llama2.c`'s `runq.c` in size
(1–2k lines). Quantization, coder and tokenizer are in the same crate. How it computes, down to
the operation order, is in the sections after *Memory*.

- **Our own engine it is:** the Phase 1 spike said go ([ENGINE-SPIKE.md](ENGINE-SPIKE.md)), so
  the fallback below isn't needed.
- **WASM stays one thread:** it is fast enough (ENGINE-SPIKE.md), and threads would need an
  unstable `-Zbuild-std` build for every edition.
- **Rejected spike criterion: "mean KL to llama.cpp's Q8_0 run at most a tenth of its KL to F32".**
  No engine meets it without copying ggml's exact float order (FMA, 8-lane AVX2 sums), which
  we refuse for determinism. A last-bit difference eventually lands an activation on a Q8_0
  rounding near-tie (on token 0, first in layer 3: [ENGINE-SPIKE.md](ENGINE-SPIKE.md)); one value then
  moves by a whole quantization step, and from there the two runs carry independent rounding
  noise, as far apart as each is from f32. The criterion now checks agreement up to the first
  differing rounding, and that our quantization is no worse than llama.cpp's against f32
  (ENGINE-SPIKE.md, *Criteria*).

- **KV cache in WASM memory, appended in place:** attention only reads it. (The POC's slowdown with
  depth was the off-the-shelf design copying the whole cache every token.)
  - **Rejected expectation: ms/token flat with depth** (the spike's first go criterion). Without
    the copy the POC's slowdown goes, but attention still reads every cached position, about as
    much work as the weights at 4,096, so time per token still grows with depth. The criterion is
    now ≤ 30 ms/token at 4,096, growing through attention only (ENGINE-SPIKE.md, *Criteria*).
- **Native build, same bits:** a CLI for test vectors, bulk encoding and offline checks of any
  address.
  - **Rejected: our own binary formats for the reference files** (the spike's `LKLOG`/`LKTOK`:
    a magic, counts, then raw arrays, parsed by hand with no bounds checks). Replaced by `.npy`:
    numpy writes and reads it, any tool can look inside, and the CLI's reader checks every
    length, so a bad file is an error rather than a panic. Reference files: 
    *Validation*.
- **A tiny test model in the repo** (*Validation*), so every change runs the forward
  pass against llama.cpp with no download. Rejected for it:
  - **SmolLM2's own tokenizer:** its 49,152 tokens and merges are 1.8 MB of metadata, and the
    embedding grows with them. A byte-level vocabulary of 300 still loads in llama.cpp; the
    tokenizer's tests use the real GGUF.
  - **SmolLM2's head size (64) and 3:1 GQA:** about three times the size. Head size 32 and 2:1
    still exercise GQA and every kernel; two Q8_0 blocks per head are covered by the real model.
  - **numpy's random generators:** numpy doesn't promise their streams across versions. Python's
    `random.Random` does, for `random()`.
  - **A golden fingerprint from llama.cpp:** its float order isn't ours, so its logits agree only
    to about 1e-6. The fingerprint is our engine's; llama.cpp's logits are checked to a tolerance.
  - **An F32 copy for the F32 path:** that path only checks the engine, against the real
    model; not worth a second file.
- **Crates where they're as good:** our own code only where a crate can't give what an edition
  needs (`no_std`, fixed operation order, bits written down in our docs); each case and its
  reason is in *Our own code, and why*.
- **GGUF loader:** ours or a light crate; parsing doesn't touch the numerics.
- **API, deliberately thin:** `open` a GGUF as a `Model` (weights and tokenizer, never changed;
  Q8_0 behind one trait, and F32 for the tools only), and make two kinds of slot from it: a
  `Decoder` (`start(address)`, `next() -> token, probability`, `bytes(token)`) and an `Encoder` (`start(text)`,
  `step()` until it gives the address), each owning its KV cache and a handle on the weights, so
  nothing is ever passed alongside the wrong thing (*API*). The raw forward pass is
  public only to the tools, behind a feature. Pages are the app's business, not the engine's.
  - **Rejected: one document slot owned by the engine** (open, decode and find all sharing it,
    as the POC's memory plan had it). A find would then close the open document, and decoding
    would disturb a find under way. Separate slots make that impossible by construction, and any
    number of them costs nothing until made: how many the app holds is a memory question
    (*Memory*), not the API's.
  - **Rejected: a `Document` value borrowing the model.** A borrow ties the slot's lifetime to
    the weights', which a worker holding state between messages can't express, and a model and
    its slots couldn't be stored side by side. Slots own a handle (an `Arc`) instead.
  - **Rejected: slots taking the model on every call** (the first version of this API: `Library`
    plus `dec.next(&lib)`). A slot could be stepped with another library than the one that made
    it: a wrong vocabulary panics, other weights give a wrong document. Only a doc comment
    prevented it.
  - **Rejected: an enum over the paths** (`Model` / `ModelState`), stepping a state passed beside
    its weights. Every call matched the pair and panicked on a mismatch the types could have ruled
    out, and every new method needed an arm per path.
  - **Rejected: public typed models** (`Q8Model`, `F32Model`) with an erased wrapper for a path
    chosen at run time. Callers would be tied to a quantization, and the wrapper would be a second
    way to do the same thing. The trait object is the only way.
  - **Rejected: the cap fixed when the model is opened.** It doesn't stop a caller passing
    another one, so it protects nothing; the edition's cap is the `CAP` constant, and each slot
    takes its own.
  - **Rejected: passing the GGUF parser's errors through.** The app can't act on which tensor is
    missing; it gets `File` or `Unsupported`, and `likely info` shows the detail.
- **Runs in a Web Worker** with a pull-based protocol: `load` (progress), `open(addr)`, `next`
  (streams `{bytes, bits}` per token), `stop`, `find(text)`, `selftest`. The UI thread never
  blocks.
- **Tokens are bytes, not characters:** a byte-level token can hold part of a UTF-8 character
  (emoji, CJK). The app decodes the stream with a standard `TextDecoder` in streaming mode, which
  holds back incomplete characters; bits stay per token.
- **Loading:** the GGUF is streamed straight into the pre-allocated WASM memory and hashed there
  (streaming SHA-256), so it's never held twice and no whole-file buffer is needed for the hash.
- **Fallback:** llama.cpp/ggml built to WASM (our own build, or wllama), same GGUF, full logits
  through a small C binding. Same in-memory KV cache, but we'd be pinning someone else's code
  paths. Used only if the spike says no.
- **Ruled out:** ONNX Runtime Web (keeps the KV copy, determinism left to its kernels); candle
  (its matrix-multiply library picks kernels by itself; even as a GGUF loader alone it would pull
  in all of `candle-core`); WebGPU engines (results vary by GPU and driver).

## Memory

**Context and memory are decided by peak memory, not deep-page speed.** Deep pages may be slow;
the reader decides whether to keep pressing NEXT.

- **Context 4,096 tokens** (the cap; after launch, also the rolling window); why, in DESIGN-MODEL.md.
- **One KV slot in the budget:** the engine gives every decoder and encoder its own KV cache
  (Engine, *API*), but 200 MB fits one at the full cap. Only the current document keeps decoder
  state; opening another document reuses its decoder. Caching other documents' state would cost
  a full KV each for little gain. A find running while a document stays open needs a second
  slot, about 245 MB in all: whether the app does that, or the budget grows, is decided with the
  app (ROADMAP, Phase 4).
- **Retrieved text is kept** for documents visited this session (tiny). Going back shows it
  instantly; NEXT past it decodes that document again from the start.
- **Allocated once at load:** weights plus the one KV slot. WASM memory never shrinks, so a fixed
  pool makes peak memory independent of what the reader does, and a device that can't afford it
  fails on the boot screen, not mid-document.
- **Peak ≈ weights + one KV slot + scratch** (activations, logits, find's batch buffers). The KV
  slot in Q8_0 is 50.1 MB at 4,096 for 135M (layout: *KV cache*; the POC's fp32 KV
  was ~190 MB). The other candidates are in MODEL-CHOICE.md.
- **Budget: 200 MB peak** (decided after the Phase 0.5 choice): weights, KV and scratch together.
  135M Q8_0 takes 144.8 + 50.1 = 194.9 MB before scratch, so scratch gets ~5 MB. A one-token step
  needs well under 1 MB (logits are 49,152 × 4 bytes = 0.2 MB), so it fits. Two things have to
  hold:
  - **Batched find** is sized to fit: full logits alone are 0.2 MB per token in the batch.
  - **No second copy of the weights** (*Decisions*, *Loading*): holding the GGUF whole in a JS buffer
    first would add 145 MB at load.

## Crates

| Crate | Kind | What |
|---|---|---|
| `likely-engine` | `no_std` + `alloc` | GGUF parsing, kernels, forward pass, KV cache, tokenizer, coder, the API (*API*). One dependency: `num-bigint` (with `num-integer` and `num-traits`), for the coder. Feature `validation`: the raw forward pass and the tools' hooks (*API*) |
| `likely-cli` | native binary (`likely`) | `info`, `logits`, `compare`, `ppl`, `bench`, `fingerprint`, `trace`, `decode`, `encode`. Uses `rayon` and `lexopt` |
| `likely-wasm` | `cdylib` | The WASM build: raw `extern "C"` exports for now, for the bench page; Phase 3 moves it to `wasm-bindgen` and adds the worker |

Source layout (`likely-engine/src`), one file per struct or trait:

- `model.rs`: the `Model` trait and `open`; `model/`: `state.rs` (the `State` trait),
  `config.rs`, `weights.rs` (the layout and helpers both paths share), and each path as
  `q8_model.rs` / `q8_state.rs` and `f32_model.rs` / `f32_state.rs`.
- `codec.rs`: the document rules and their small types; `codec/`: `decoder.rs`, `encoder.rs`.
- `error.rs`, `coder.rs` (the arithmetic coder), `tokenizer.rs` (+ `tokenizer/`), `gguf.rs`,
  `kernels.rs`, `math.rs`, `f16.rs`, `par.rs`.

Threads come from outside through `Parallel` (the CLI's is rayon), since the engine is `no_std`.

## Our own code, and why

Where a crate could do the job, why we wrote our own, or now don't:

| Ours | A crate instead | Why |
|---|---|---|
| GGUF parser (`gguf.rs`) | `ggus`, `gguf-rs`, `gguf-rs-lib`, candle's reader | Ours is `no_std`, zero-copy over one buffer (the weights live once in WASM memory) and about 370 lines plus tests. Checked in Phase 2 (December 2026): `ggus` 0.5 (MIT, last release June 2025) is zero-copy too, but needs `std` and brings `regex`, `indexmap`, `num_enum` and `ggml-quants`, 4.7k lines; `gguf-rs` 0.1 (MIT) is a CLI as much as a library, with `clap`, `comfy-table`, `serde_json` and a logger as hard dependencies; `gguf-rs-lib` 0.3 (MIT, active) builds `no_std`, but reads through `std::io::Read` into owned buffers and is 13.8k lines with a writer we don't need |
| `exp` (f32) | `libm::expf` | The SIMD kernel must do the same operations lane by lane, so the formula has to be ours (*Kernels and operation order*) |
| `dexp`, `ln`, `sin_cos` (f64) | `libm` | Their bits are part of an edition (RoPE angles, the coder), so the algorithm is written down here and can be reimplemented from this file; `libm`'s results are only reproducible by using `libm` |
| `sqrt` | `libm::sqrtf` | Same bits either way (correctly rounded is unique); ours saves a dependency for one function. Switch if `libm` comes in for something else |
| `round_even` | `f32::round_ties_even` | `std` only, not `core` |
| `Fnv` | `fnv` | The fingerprint hashes whole 32-bit words, not bytes (*Validation*); five lines |
| Tokenizer (`tokenizer.rs`) | HF `tokenizers`, `tiktoken-rs` | `tokenizers` needs `std` and brings Oniguruma (C) or `fancy-regex`, and much we don't use. Ours is about 300 lines, `no_std`, and reads the GGUF's vocabulary. Its rules are written down in *Tokenizer*, so an edition doesn't depend on a crate's version |
| Pre-tokenizer split | `regex`, `fancy-regex` | `regex` can't do the lookahead `\s+(?!\S)`. `fancy-regex` can, but a crate's Unicode tables follow its version, and a hand-written split is about 50 lines |
| Unicode tables (`tokenizer/unicode.rs`, from `tools/unicode_tables.py`) | `unicode-general-category`, `regex-syntax`'s tables, Rust's `char::is_alphabetic` | We need the version that matches the reference (16.0.0: *Tokenizer*), pinned for the edition; crates and `core` move to the newest. Generated from the UCD files by our script: 6.4 KB |
| `Parallel` | `rayon` in the engine | The engine is `no_std`; rayon is behind `Parallel` in the CLI |
| Kernels (matvec, softmax, …) | BLAS, `gemm`, candle | A fixed operation order, ggml's Q8_0 rounding, no FMA, and SIMD equal to scalar bit for bit; libraries choose order and FMA per CPU |
| f16 ↔ f32 (`f16.rs`) | `half` | Checked: the same bits on every f32, NaN payloads aside (ours always writes the quiet NaN `0x7e00`; finite inputs never make one). But `half` 2.7 always brings `zerocopy` and its proc-macro chain (`syn`, `quote`), built for every engine target, into a crate with no other dependencies; ours is 45 lines with tests. Switch if `half` drops that, or the engine takes on proc macros anyway |
| `.npy` reader (CLI, `files.rs`) | `npyz` | `npyz` brings about 20 crates (`pest`, `num-bigint`, proc macros, a C build script) to read two kinds of array; ours reads exactly those (`<i4`, `<f4`, C order) in about 80 lines, checking every length |
| ~~CLI arguments~~ | `lexopt` (now used) | No reason to keep ours; `lexopt` has no dependencies |

## Model shape

The engine follows llama.cpp's conventions for these files: tensor names, metadata keys, and
Q/K weights already permuted by its converter for RoPE. The shape is read from the GGUF metadata
(`llama.*` keys), never hard-coded; the engine refuses a file whose
architecture isn't `llama` or whose tensor types it doesn't implement. SmolLM2-135M:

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

Tensors (Q8_0 file: 211 Q8_0, 61 F32): `token_embd.weight` (Q8_0, 576 × 49,152, also the output
layer: there is no `output.weight`), `output_norm.weight` (F32), and per layer `blk.N.`
`attn_norm`, `ffn_norm` (F32), `attn_q` (576 → 576), `attn_k`, `attn_v` (576 → 192),
`attn_output` (576 → 576), `ffn_gate`, `ffn_up` (576 → 1,536), `ffn_down` (1,536 → 576), all Q8_0.
The F32 file has the same tensors, all F32.

## GGUF

- **Our own parser,** zero-copy over one byte buffer: header, metadata, tensor infos, then
  tensors as slices into the buffer at `data_offset + offset` (alignment `general.alignment`,
  default 32). Nothing is copied, so the weights live once in memory. Native reads the file into
  one buffer; WASM gets the buffer written into its memory by JS (later: streamed, Phase 2).
- GGUF v3 only. Tensor types: F32 and Q8_0 (the F32 file is native-only, for the F32 path).
- Q8_0 blocks are 34 bytes (fp16 scale `d`, then 32 × i8), so unaligned; read bytewise, and WASM
  loads need no alignment anyway.
- Metadata is 1.8 MB of the file, nearly all the tokenizer (*Tokenizer*).
- **Kept over a crate** (checked in Phase 2: *Our own code, and why*). Streaming load fits it as
  is: the bytes stream into the pre-allocated buffer, then it parses once the buffer is full.

## Tokenizer

`tokenizer.rs`: byte-level BPE as HF `tokenizers` does it for SmolLM2 (`tokenizer.json`: no
normalizer; pre-tokenizer `Digits(individual_digits)` then `ByteLevel`; BPE with no unknown
token and no byte fallback), and as llama.cpp does for `tokenizer.ggml.pre = smollm`. Only find
tokenizes; decoding only looks up each token's bytes (DESIGN.md, *Determinism and editions*).

- **From the GGUF:** `tokenizer.ggml.model` must be `gpt2` and `.pre` `smollm`, otherwise the
  file is refused. `tokenizer.ggml.tokens` (49,152, in GPT-2's byte-level text) and
  `tokenizer.ggml.merges` (48,900, `"left right"` by rank) are turned once into:
  - each token's bytes, concatenated;
  - a token per single byte;
  - the merges sorted by `(left id, right id)` → `(rank, merged id)`, for binary search.

  About 1.3 MB in all. A merge whose parts or result isn't a token is an error, and so is a
  token that isn't byte-level text.
- **GPT-2's byte map:** the bytes `!`…`~`, 0xa1…0xac and 0xae…0xff stand for the same code
  point; the other 68 stand for U+0100…U+0143, in byte order.
- **Pre-tokenizer:** every `\p{N}` code point is a piece of its own. Each stretch between them is
  then split by `'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+`.
  The split is written out by hand, after llama.cpp's `unicode_regex_split_custom_gpt2`, since
  the lookahead is beyond the `regex` crate. A stretch ends where a number was split off, so
  `\s+(?!\S)` takes a whole whitespace run before a digit, as HF does.
- **Unicode classes** come from `tokenizer/unicode.rs`, generated by `tools/unicode_tables.py`
  from **Unicode 16.0.0**'s `UnicodeData.txt` (letter: Lu Ll Lt Lm Lo; number: Nd Nl No) and
  `PropList.txt` (`White_Space`). The UCD files are pinned by SHA-256. The table is 1,610 runs of
  `start << 2 | class` (6.4 KB), searched by binary search. 16.0.0 is what HF's regex engine
  (Oniguruma) has (DESIGN-MODEL.md, *Model and weights*). `tools/tokenizer_vectors.py` compares every
  code point's class with HF's. They differ only on 13 digits new in Unicode 17 (U+11DE0–U+11DE9
  and U+16FF4–U+16FF6), which HF's `Digits` (Rust's `char::is_numeric`) splits off and its regex
  doesn't know.
- **BPE,** per piece: one token per byte, then repeatedly merge the adjacent pair with the lowest
  rank, the leftmost on ties, until no pair has a merge. A heap of candidate merges over a
  linked list of symbols does this; entries made stale by an earlier merge are skipped.
- **Bytes no token has** (DESIGN-MODEL.md, *Model and weights*) are dropped, as HF does: the
  pre-tokenizer still sees them, then BPE leaves them out of the piece before merging, so their
  neighbours in the piece can merge. llama.cpp drops them only after merging, so they keep their
  neighbours apart (`==`, U+0004, `==`: one token `====` in HF, two `==` in llama.cpp). `encode` returns whether any were dropped, for find's warning.
- **Decoding:** `token_bytes(id)` is the token's text with the byte map undone. A control token
  (ids 0–16, such as `<|endoftext|>`) gives its text; the decoder decides what token 0 does.
- **Special-token strings in a text are plain text:** `<|endoftext|>` typed into find is
  tokenized like any other text (HF: `encode_special_tokens`; llama.cpp: `parse_special` off).
- **Vectors:** `tools/tokenizer_vectors.py` tokenizes 244 texts with HF `tokenizers` on the
  pinned `tokenizer.json`, and with the pinned llama.cpp on the dev edition's GGUF. The texts are
  written out ones (Unicode, CJK, emoji, code, whitespace runs, digits, contractions, control
  bytes) plus random ones from a fixed seed. It writes
  `engine/likely-engine/tests/tokenizer_vectors.txt`, with the pre-tokenizer's pieces and HF's
  ids. llama.cpp agrees with HF on all but that one. The script also checks the class table
  against HF's on every code point. The tests that use the vectors need the GGUF, so they are
  `#[ignore]`d:
  `cargo test --release -p likely-engine --features validation --test tokenizer -- --ignored`
  (the GGUF from
  `$LIKELY_GGUF`, or `.cache/weights/` in the repo).

## Forward pass (one token)

Llama, as llama.cpp computes it for these files. `x` is the residual stream (576 × f32); `pos`
is the token's position (token 0, `<|endoftext|>`, at position 0).

1. `x = dequantize(token_embd[token])` (`q × d`, f32).
2. Per layer:
   - `h = rmsnorm(x) ⊙ attn_norm`; `qa = quantize_q8_0(h)`.
   - `q = attn_q · qa`, `k = attn_k · qa`, `v = attn_v · qa` (matvec, below).
   - RoPE on `q` and `k` at `pos`; `k` and `v` appended to the KV cache (quantized).
   - Attention per query head (below); the 9 heads' outputs concatenated, quantized,
     `x += attn_output · quantize_q8_0(o)`.
   - `h = rmsnorm(x) ⊙ ffn_norm`; `qa = quantize_q8_0(h)`;
     `g = ffn_gate · qa`, `u = ffn_up · qa`; `a = silu(g) ⊙ u`;
     `x += ffn_down · quantize_q8_0(a)`.
3. `logits = token_embd · quantize_q8_0(rmsnorm(x) ⊙ output_norm)` (49,152 rows: the largest
   matvec, 28 MB of the 145).

The **F32 path** (native only, for validation) is the same steps on the F32 GGUF with no
quantization anywhere: plain f32 matvecs and an f32 KV cache.

## Kernels and operation order

Every float operation happens in one fixed order, the same natively and in WASM, scalar or SIMD
(DESIGN.md, *Determinism and editions*). No FMA, no relaxed SIMD, no libm.

- **f16 → f32 and f32 → f16:** our own bit conversions (round to nearest even), since Rust's
  `f16` isn't stable (*Our own code, and why*); the kernels look f16 → f32 up in a 65,536-entry
  table.
- **`quantize_q8_0`** (ggml's `quantize_row_q8_0`), per block of 32: `amax = max |x_j|`;
  `d = amax / 127`; `id = d ≠ 0 ? 1/d : 0`; `q_j = round(x_j × id)`; the block stores
  `f16(d)`. Rounding is **ties to even** (adding and subtracting 1.5 × 2²³, exact for |x| < 2²²), as in
  ggml's x86 SIMD path; ggml's scalar reference uses `roundf` (ties away), so ties can differ from
  llama.cpp's scalar build. `id` comes from the unrounded `d`, as in ggml.
- **Q8_0 dot** (ggml's `vec_dot_q8_0_q8_0`): per block, the integer sum `Σ qx_j × qy_j` (exact in
  i32, so any order); then `sum += sumi as f32 × (dx × dy)`, **blocks in order**, in f32.
- **Matvec:** one Q8_0 dot per output row. SIMD vectorizes **across rows** (each lane a different
  row, each still summing its blocks in order) and within a block's integer sum; threads split
  rows. Results are identical for any lane or thread count. In WASM, four rows at a time, one
  lane per row: `x` widened to i16 once per matvec, each block's integer sum through
  `i32x4.dot_i16x8` (one `pmaddwd` on x86, against ~2× the instructions for `extmul`), the four
  rows' sums transposed into one vector, then the scale step lane-wise. Fast enough
  (ENGINE-SPIKE.md), so no lane-striped block order.
- **RMSNorm** (ggml's): each `x²` in f32, accumulated in f64 in index order,
  `mean = (Σ / n) as f32`, `scale = 1 / sqrt(mean + eps)` in f32; `x × scale`, then `× weight`.
- **`sqrt`:** ours, correctly rounded through an integer square root (`u64::isqrt`), since `core`
  has none; tested against the hardware's on a sweep of all f32s. Only RMSNorm and the attention
  scale use it.
- **RoPE:** llama.cpp's normal mode (adjacent pairs `(2i, 2i+1)`, the converter having permuted
  Q/K): `θ_i = pos × base^(−2i/64)` for i in 0..32, rotate each pair by `θ_i`:
  `(x₀ cos − x₁ sin, x₀ sin + x₁ cos)` in f32. Per token, in f64: `base^(−2i/64)` is
  `dexp(−(2i/64) × ln base)` (the coder's `dexp`; our `ln`: m × 2^e with m in [√½, √2),
  `2·atanh((m−1)/(m+1))` as a series to the 23rd power), then `θ_i = pos × that`, then `sin` and
  `cos` (reduced by π/2 in three parts, fdlibm's constants, then Taylor series to the 17th/18th
  power on |r| ≤ π/4), each rounded to f32. All within 1e-12 of libm's for the angles that occur.
- **Attention,** per query head (head `h` reads KV head `h / 3`): `q` quantized to Q8_0; score
  per cached position `s_t = dot_q8_0(q, k_t) × 0.125` (1/√64, exact); softmax over `t = 0..=pos`:
  `m = max s`, `e_t = exp(s_t − m)`, `S = Σ e_t` in position order, `w_t = e_t / S`; output
  `o = Σ w_t × dequantize(v_t)` in position order, f32. At context 4,096 this is about as much
  work as all the weight matvecs, so it matters for speed. A head's keys are laid out as a Q8_0
  matrix with one row per position, so the scores are one matvec (the same kernel, SIMD across
  positions); the output keeps the head's 64 sums in registers across positions. Heads are
  independent jobs for threads.
- **No KV rotation.** llama.cpp (from the `v1.1.1` we pin) rotates Q, K and V by a 64 × 64
  Hadamard matrix before a quantized KV cache, and the attention output back
  (`LLAMA_ATTN_ROT_DISABLE` turns it off). It buys nothing measurable here (DESIGN-MODEL.md, *Quantization
  scheme*), so we don't; our reference dumps run llama.cpp with it off.
- **`exp`:** ours, in f32, the coder's `dexp` scheme cut down: 0 below −87 and +∞ above 88
  (so `2^k` is always a normal f32); `k = round_even(x / ln 2)`, `r = (x − k·LN2_HI) − k·LN2_LO`
  (`LN2_HI` with 16 significant bits, so `k·LN2_HI` is exact), Taylor to r⁷ by Horner, times
  `2^k` built from bits; within 2 ulp. SIMD does the same operations lane by lane. One call per
  cached position per head per layer, ~1.1 M per token at 4,096. The coder keeps its f64 `exp`
  (*Coder*).
- **SiLU:** `x / (1 + exp(−x))`.

## KV cache

Q8_0, allocated once for 4,096 positions: per layer, K and V, 3 KV heads × 64 values = 6 Q8_0
blocks (204 bytes) each per position, so 30 × 2 × 204 = 12,240 bytes per token, 50.1 MB in all.
Layout `[layer][K|V][kv head][position][2 blocks]`, so a head's keys are contiguous and
attention streams through them. Written once per token (K after RoPE), then only read. The F32
path has its own f32 cache.

## Coder

The POC's algorithm: `dexp`, `quantize` and `fnv` in `poc/coder.js` and `poc/library.js`, which
the port is tested against on synthetic frequency tables. This file and the edition's test
vectors define the coder, not the POC (why each choice, and why the POC isn't binding:
DESIGN.md, *Coder*). In `coder.rs`, model-free (the caller runs the forward pass); the exact
interval uses `num-bigint` 0.5 (`no_std` + `alloc`, MIT/Apache):

- **`exp(x)`, f64, for x ≤ 0:** `0` if x < −50. Otherwise `k = round(x × INV_LN2)` with JS
  `Math.round` semantics (nearest, **ties toward +∞**; Rust's `f64::round` rounds ties away from
  zero, so it differs on negative ties), `INV_LN2 = 1 / 0.6931471805599453`. Then
  `r = (x − k × LN2_HI) − k × LN2_LO` with `LN2_HI = 0.6931471803691238`,
  `LN2_LO = 1.9082149292705877e-10`; Horner over `1/n!` from n = 13 down to 0 (each `1/n!` is
  `1 / (n! as f64)`); times `2^k` from a table built by exact halving. Only `+ − × ÷` and rounding.
- **Logits → frequencies:** logits as f64; `m` = the max; `p_i = exp(l_i − m)`; `S = Σ p_i`
  summed in token-id order; `scale = (2²⁴ − V) / S` computed first; then
  `freq_i = 1 + floor(p_i × scale)`. The total `T = Σ freq_i ≤ 2²⁴`.
- **Exact interval:** `[low, low + range) / 2^K`, starting at `range = 2⁶⁴`, `K = 64`, in
  arbitrary-precision integers. Before each symbol, while `range < 2⁴⁰`, shift both up by 32 bits
  (`K += 32`). Nothing is ever truncated except `r = floor(range / T)`, done identically on both
  sides; sub-intervals in token-id order, each `freq_i × r` wide, the last taking the remainder.
- **Shortest address:** the point `v / 2ⁿ` with the fewest bits inside the final interval
  `[low, high) / 2^k`: empty if `low` = 0; otherwise, with `sh` = bit length of
  `(low − 1) XOR (high − 1)`, minus 1: `v = (high − 1) >> sh`, `n = k − sh` (the bits the two
  share, then a 1). Tested against trying every `n` in turn, on every interval of a small `k`.
- **Address text** (the format: DESIGN.md, *Mapping*): written with the last character padded
  with zero bits and trailing `0` characters dropped; read case-insensitively, skipping
  whitespace and `- . : /`, with `n` = 5 × the characters read.
- **Fingerprint:** 32-bit FNV-1a (offset basis `0x811c9dc5`, prime `0x01000193`), XORing in each
  whole 32-bit frequency (not bytes), over every frequency table used, in order.

## API

Every object owns what it uses, so nothing can be paired with the wrong thing and no call checks
that it matches: there is nothing to pass but the work. The document rules (DESIGN.md, *Mapping*)
live in the engine, so the CLI and the app share them. Pages are the app's business, not the
engine's.

- **`open(bytes) -> Box<dyn Model>`**: the one place a path is chosen, from the GGUF's token
  embedding: Q8_0, or F32 (the F32 path exists only with `validation`; without it an F32 file
  is `Error::Unsupported`, since its addresses aren't the edition's). The paths themselves
  (`Q8Model`, `F32Model`) are private; callers see the trait, so nothing is tied to a
  quantization. The weights borrow the buffer (lifetime `'a`), never copied.
- **`Model`**: the weights and the tokenizer, never changed after loading. A cheap handle (an
  `Arc`) inside, so everything it makes holds the weights and stays valid after the model value
  is dropped. `name()` (`Q8_0` or `F32`, for reports), and the two kinds of slot,
  `decoder(cap)` and `encoder(cap)`: each with its own KV cache for `cap` tokens (allocated
  then, once), frequency table and interval, so none affects another and any number can run,
  interleaved or on several threads. `cap` is per slot (`CAP` = 4,096 for the edition); 0 or past
  `llama.context_length` is `Error::Cap`. The trait is sealed: only the engine's paths implement
  it. A slot gets the tokenizer through its own state, which holds the model's handle, so it
  holds one handle, not a state and a tokenizer that would have to match.
- **`Decoder`** (address → document): `start(address)`, then `next(par)` until it returns
  `None`. Each call runs one token and returns it: id, and `freq` / `total` as the coder saw
  them; `bytes(id)` gives its bytes (a plain value, so the decoder stays free to query while the
  caller holds it) (bits = log₂(total / freq), left to the caller: display only, and `no_std` has no
  `log2`). Token 0 is run first; the model choosing end-of-text ends the document, and it is
  returned too (no bytes; its cost is part of the address); so does the cap's last token, so the
  KV cache never needs more than cap positions. Then `end()` (`Eot` or `Cap`), `shortest()` and
  `fingerprint()` (the coder fingerprint, as the self-test checks it). Control tokens other than
  end-of-text (ids 1–16) give their text.
- **`Encoder`** (text → address, find): `start(text)` tokenizes the text and appends
  end-of-text unless it has cap tokens; more is `Error::TooLong { tokens }`. Then `step(par,
  max)` codes up to `max` tokens per call, so the worker can report progress (`progress()`) and
  stop between calls, and batched prefill can later take `max` as its batch. The last call
  returns `Found`: the shortest address, the token count, and `dropped` if bytes no token has
  were left out.
- **`Error`**: `File` (not a GGUF we read), `Unsupported` (a model we can't run), `Cap`,
  `TooLong { tokens }`. No parser detail: the app can't act on it, and `likely info` shows it.
- **`validation` feature** (the CLI, the tests, today's bench build; never the app's WASM):
  the F32 path; `Model::state(max_ctx)`, the raw forward pass as a `State` (`step(token, par)
  -> logits`, `reset`, `step_traced` on the Q8_0 path for `likely trace`); `Model::cfg`;
  `Model::tokenizer()`, `None` for a GGUF whose tokenizer we can't read (the tools still run its
  forward pass; slots are then `Error::Unsupported`); `fingerprint`; and the `gguf` module. Decoders and encoders run on the same states inside, as `Box<dyn State>`:
  one virtual call per token, nothing next to the forward pass, which stays monomorphized within
  each path.
- **The coder's own types** are `coder::{IntervalDecoder, IntervalEncoder}`: one step per
  frequency table, model-free (*Coder*).

## Validation

Keeping the engine correct and deterministic from Phase 2 to the freeze and after. "Correct"
means close to llama.cpp on the same GGUF (an independent implementation on identical weights);
"deterministic" means bit-identical everywhere, which is what an edition needs. The spike's
go/no-go criteria and results are in [ENGINE-SPIKE.md](ENGINE-SPIKE.md).

### Tools

- **llama.cpp reference dumps:** `tools/reference.py` (the pinned build's `llama.dll` through
  ctypes, as `measure.py` does) tokenizes each corpus slice as llama-perplexity does, and writes
  llama.cpp's logits for the first 512 tokens, one token at a time from token 0, into
  `.cache/reference/`: the Q8_0 GGUF with a Q8_0 KV cache and flash attention, its KV rotation
  off (*No KV rotation*), and the F32 GGUF with f32 everywhere. Until the tokenizer exists
  (Phase 2), these ids are also the engine's input. The files, all `.npy` (`numpy.save`; read by
  the CLI's `files.rs`):
  - `<slice>.tokens.npy`: the slice's token ids, int32, `[count]`. Whether a chunk starts with
    BOS comes from the GGUF (`tokenizer.ggml.add_bos_token`), as in llama-perplexity.
  - `<GGUF tag>.<slice>.n<N>[.rot].inputs.npy`: the n input ids, int32, `[n]`: token 0, then the
    slice's first n − 1 tokens.
  - `<GGUF tag>.<slice>.n<N>[.rot].logits.npy`: llama.cpp's logits, float32, `[n, vocab]`, row i
    the logits after input i.
- **Trace:** `reference.py trace` runs token 0 through both engines and compares every
  intermediate tensor, from llama.cpp's eval callback and `likely trace` (the engine's
  `step_traced`, which hands each tensor to a closure under llama.cpp's name, `attn_norm-0` …
  `l_out-29`).
- **`likely logits`** runs the same ids and compares per position: max |Δlogit|, KL divergence,
  top-1 and top-5 agreement.
- **`likely ppl`** does what `llama-perplexity` does (chunks of 4,096 tokens, the first token
  replaced by BOS only if the vocabulary asks for it, which SmolLM2's doesn't; the second half of
  each chunk scored) on the same tokens, so it compares with `measure.py`'s
  numbers chunk for chunk.
- **Logit fingerprint:** 32-bit FNV-1a over the bit patterns of every logit at every step: the
  forward pass alone. The coder's fingerprint (*Coder*) adds the frequency tables on top from
  Phase 2.
- **`likely bench`** and the bench page: fill the KV cache to depth `n`, then time 20
  single-token steps; `n` = 16, 1,024, 4,076 (so the timed steps end at 4,096).

### Correctness from Phase 2 on

Fast tests run on every change with no download; the rest need the real GGUF (cached in CI).

- **Kernels, without a model** (done): f16 ↔ f32 over all 65,536 f16 values and the f32 edge
  cases; `quantize_q8_0` on ties, zeros and extremes; each SIMD kernel against its `scalar`
  version on random inputs and edge cases, bit for bit (*Building and testing*); `exp`, `sin`,
  `cos` against the f64 values to a stated error; `dexp` against golden values from `coder.js`.
- **CLI, without a model** (done): `info`, `compare`, usage, and bad or truncated files (an
  error, never a panic). The commands that run a model run on the tiny test model (below).
- **Coder, without a model** (done): vectors from `coder.js` (`tools/coder-vectors.js`, into
  `likely-engine/tests/coder-vectors.json`) on a synthetic model (described in the script) that
  the test rebuilds bit for bit: frequency tables (totals, fingerprints, edge cases at
  vocabularies 1 to 49,152), decoded documents (tokens, end, shortest address, fingerprint),
  encodings and address parsing; round trips (the shortest address and the encoding give the
  same document, appended zeros change nothing); the top of the interval decodes to the last
  token. The coder's `exp` is `dexp`, tested with the kernels.
- **Tiny test model** (done): `engine/testdata/tiny.gguf`, 81 KB, written by `tools/tiny.py`
  with gguf-py, byte for byte the same on every run. SmolLM2-135M's structure, smaller: 2 layers,
  width 64, 2 query heads on 1 KV head of 32 (one Q8_0 block), FFN 64, tied embedding, Q8_0
  matrices and F32 norms; a byte-level `gpt2` vocabulary of 300 (`<|endoftext|>` as id 0, BOS,
  EOS and unknown; the 256 bytes; SmolLM2's first 43 merges), so llama.cpp loads it. Random
  weights from a fixed seed. Next to it, llama.cpp's logits on it (`reference.py tiny`: a fixed
  sentence's first 31 tokens after token 0, `tiny.n32.{inputs,logits}.npy`, the same settings as
  the other dumps). Tested in milliseconds, with no download:
  - the engine (`likely-engine/tests/tiny.rs`, natively and under wasmtime, scalar and SIMD128):
    within 1e-3 of llama.cpp's logits at every position, the same top-1 (measured: 1e-6 or
    less, the Q8_0 roundings all agree); logit fingerprints against golden values, also with the
    work split and run out of order: over 256 greedy steps (`fingerprint()` itself, though greedy
    decoding repeats one token from step 1 on this model), and over 256 fixed tokens spread over
    the vocabulary, which must give at least 32 distinct top-1 predictions;
  - every `likely` command that runs a model (`likely-cli/tests/cli.rs`): `logits` (1 and 3
    threads), `ppl` (against the same sum on llama.cpp's logits), `bench`, `fingerprint` (1 and 4
    threads), `trace` (llama.cpp's tensor names and sizes).
- **Tokenizer** (done): unit tests without a model (byte map, classes, pre-tokenizer, BPE on a
  tiny vocabulary); the tiny test model's tokenizer read from its GGUF (300 tokens, 43 merges) and
  checked against llama.cpp's tokens for the text behind `tiny.n32.inputs.npy`, with no download
  (`likely-engine/tests/tiny.rs`); then *Tokenizer*'s vectors on the real vocabulary: pieces and
  ids against HF `tokenizers`, and detokenizing gives back the input bytes, less those no token
  has.
- **API, on the tiny test model** (done; `likely-engine/tests/codec.rs`, without the
  `validation` feature, natively and under wasmtime): golden coder fingerprints for two fixed addresses (one ends at end-of-text, one at a
  cap of 256); a random address's shortest address, and the address with zeros appended, decode
  to the same document; find then decode gives the text back, and find's address is the
  document's shortest; any `step` chunk size gives the same address; the empty text and address;
  the cap (a text of exactly cap tokens gets no end-of-text and decodes back, one more is
  `TooLong`, random documents stop there); bad caps and bad files refused; idle slots; two
  decoders and an encoder stepped in turn give what each gives alone, and (natively) a decoder
  and an encoder moved to two threads after their model is dropped. The CLI's `decode` and `encode` (`likely-cli/tests/cli.rs`): round trip, stdin,
  `--tokens`, `--cap`, and errors.
- **Real model:** the spike's criteria 1–3 (ENGINE-SPIKE.md) stay as regression tests (on fewer tokens); golden
  logit and coder fingerprints at 256 / 1,024 / 4,096 tokens for fixed addresses; round trips
  (empty, Unicode, gibberish, cap-length): encode, decode, same text, and the shortest
  address decodes to it.
- **Everywhere the same:** the golden fingerprints natively, in Node and, from Phase 3, in
  headless Chrome and Firefox in CI (Safari by hand); 1 and N threads.
- **After the freeze:** a change to the engine must reproduce every `v1` golden fingerprint, or
  it is a new edition. The published vectors and the native CLI let anyone check an address
  offline.

## WASM build

- `wasm32-unknown-unknown` with `-C target-feature=+simd128`; kernels use `core::arch::wasm32`
  SIMD128 intrinsics behind `cfg(target_feature = "simd128")`, with a scalar path in the same
  order (tests check both agree).
- **Threads** need `+atomics,+bulk-memory` and a `core`/`alloc` rebuilt with them, which on our
  pinned stable toolchain means `-Zbuild-std` (nightly or `RUSTC_BOOTSTRAP`). **WASM stays one
  thread:** one thread meets the speed criterion, so no unstable build for an edition; threads
  remain a native-only option (the CLI's `--threads`), checked to give the same bits.
- **Runs in:** a WASM runtime outside the browser (Deno or Node in the spike, Node in CI from
  Phase 3), and Chrome and Firefox through the bench page `engine/web/`, served with COOP/COEP
  (as `poc/serve.py` does) with the GGUF from `.cache/weights/`.

## Building and testing

From `engine/`. Development tools, pinned: the Rust toolchain in `rust-toolchain.toml` (rustup
installs it with its targets), and **wasmtime** at the version CI pins (`WASMTIME_VERSION` in
`.github/workflows/engine.yml`; `cargo install wasmtime-cli --locked --version <that>`), the
runner for the WASM tests (`.cargo/config.toml`). CI (`.github/workflows/engine.yml`) runs all of
the following on every pull request that changes `engine/` or the workflow; its `engine` job, the
one for branch protection to require, passes on pull requests that change neither:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo clippy -p likely-engine --all-targets -- -D warnings               # without `validation`
cargo build --release                                                    # native, `likely`
cargo build --release --target wasm32-unknown-unknown -p likely-wasm     # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo build --release \
    --target wasm32-unknown-unknown -p likely-wasm --target-dir target/simd
cargo test --release                                                     # native
cargo test --release -p likely-engine --test codec                       # without `validation`
cargo test --release -p likely-engine --features validation --target wasm32-wasip1   # WASM, scalar
RUSTFLAGS="-C target-feature=+simd128" cargo test --release -p likely-engine \
    --features validation --target wasm32-wasip1 --target-dir target/simd           # WASM, SIMD128
```

Natively the kernel tests compare `scalar` with itself; built with SIMD128 they compare the real
SIMD kernels.
