# Validation

How the engine is kept correct and deterministic: the tools, the reference files, and the test
inventory. "Correct" means close to llama.cpp on the same GGUF (an independent implementation on
identical weights); "deterministic" means bit-identical everywhere, which is what an edition needs.
Commands: `engine/README.md` and `tools/README.md`.

## Tools

What reads the reference files, compares and scores is `likely-engine-validation`
([engine.md#crates](engine.md#crates)), which the CLI's commands below and the tests share.

- **llama.cpp reference dumps:** `tools/reference.py` (the pinned build's `llama.dll` through
  ctypes) tokenizes each corpus slice as llama-perplexity does, and writes llama.cpp's logits for
  the first 512 tokens, one token at a time from token 0, into `.cache/reference/`: the Q8_0 GGUF
  with a Q8_0 KV cache and flash attention, its KV rotation off, and the F32 GGUF with f32
  everywhere. The files, all `.npy` (`numpy.save`; read by `likely-engine-validation`'s `files`; why:
  [0023](../decisions/0023-npy-reference-files.md)):
  - `<slice>.tokens.npy`: the slice's token ids, int32, `[count]`. Whether a chunk starts with BOS
    comes from the GGUF (`tokenizer.ggml.add_bos_token`), as in llama-perplexity.
  - `<GGUF tag>.<slice>.n<N>[.rot].inputs.npy`: the n input ids, int32, `[n]`: token 0, then the
    slice's first n − 1 tokens.
  - `<GGUF tag>.<slice>.n<N>[.rot].logits.npy`: llama.cpp's logits, float32, `[n, vocab]`, row i
    the logits after input i.
- **Trace:** `reference.py trace` runs token 0 through both engines and compares every intermediate
  tensor, from llama.cpp's eval callback and `likely trace` (the engine's `step_traced`, which hands
  each tensor to a closure under llama.cpp's name, `attn_norm-0` … `l_out-29`), up to the first
  Q8_0 activation rounding that differs. It saves both, in `likely trace`'s format (per tensor: u32
  name length, the name, u32 count, the f32s): `token0.trace` (ours) and `token0.llama.trace`.
- **`likely logits`** runs the same ids and compares per position: max |Δlogit|, KL divergence,
  top-1 and top-5 agreement.
- **`likely ppl`** does what `llama-perplexity` does (chunks of 4,096 tokens, the first token
  replaced by BOS only if the vocabulary asks for it, which SmolLM2's doesn't; the second half of
  each chunk scored) on the same tokens, so it compares with `measure.py`'s numbers chunk for chunk.
- **Logit fingerprint:** 32-bit FNV-1a over the bit patterns of every logit at every step: the
  forward pass alone. The coder's fingerprint ([coder.md](coder.md)) adds the frequency tables.
- **`likely bench`** and the bench page: fill the KV cache to depth `n`, then time 20 single-token
  steps; `n` = 16, 1,024, 4,076 (so the timed steps end at 4,096).

## Tiny test model

`engine/testdata/tiny.gguf`, 81 KB, written by `tools/tiny.py` with gguf-py, byte for byte the same
on every run. SmolLM2-135M's structure, smaller: 2 layers, width 64, 2 query heads on 1 KV head of
32 (one Q8_0 block), FFN 64, tied embedding, Q8_0 matrices and F32 norms; a byte-level `gpt2`
vocabulary of 300 (`<|endoftext|>` as id 0, BOS, EOS and unknown; the 256 bytes; SmolLM2's first 43
merges), so llama.cpp loads it. Random weights from Python's `random.Random` with a fixed seed.
Next to it, llama.cpp's logits on it (`reference.py tiny`: a fixed sentence's first 31 tokens after
token 0, `tiny.n32.{inputs,logits}.npy`). Why: [0024](../decisions/0024-tiny-test-model.md).

## Tokenizer vectors

`tools/tokenizer_vectors.py` tokenizes 244 texts with HF `tokenizers` on the pinned
`tokenizer.json`, and with the pinned llama.cpp on the dev edition's GGUF. The texts are written-out
ones (Unicode, CJK, emoji, code, whitespace runs, digits, contractions, control bytes) plus random
ones from a fixed seed. It writes `engine/likely-engine/tests/tokenizer_vectors.txt`, with the
pre-tokenizer's pieces and HF's ids. llama.cpp agrees with HF on all but one. The script also
checks the class table against HF's on every code point. The tests that use the vectors need the
GGUF, so they are `#[ignore]`d.

## Tests

Fast tests run on every change with no download; the rest need the real GGUF.

- **Kernels, without a model:** f16 ↔ f32 over all 65,536 f16 values and the f32 edge cases;
  `quantize_q8_0` on ties, zeros and extremes; each SIMD kernel against its `scalar` version on
  random inputs and edge cases, bit for bit; `exp`, `sin`, `cos` against the f64 values to a stated
  error; `dexp` against golden values from `coder.js`; the batched matmul against one matvec per
  token at several tile sizes.
- **CLI, without a model:** `info`, `compare`, usage, and bad or truncated files (an error, never a
  panic).
- **Coder, without a model:** vectors from `coder.js` (`tools/coder-vectors.js`, into
  `likely-engine/tests/coder-vectors.json`) on a synthetic model the test rebuilds bit for bit:
  frequency tables (totals, fingerprints, edge cases at vocabularies 1 to 49,152), decoded
  documents (tokens, end, shortest address, fingerprint), encodings and address parsing; round
  trips; the top of the interval decodes to the last token.
- **Tiny test model,** in milliseconds:
  - the engine (`likely-engine/tests/tiny.rs`, natively and under wasmtime, scalar and SIMD128):
    within 1e-3 of llama.cpp's logits at every position, the same top-1 (measured: 1e-6 or less);
    logit fingerprints against golden values: over 256 greedy steps (again after a reset), and
    over 256 fixed tokens spread over the vocabulary, which must give at least 32 distinct top-1
    predictions; batched logits against one-token steps, bit for bit, at batch
    sizes 1, 2, 5 and 16 over 40 tokens (batches crossing one another's boundaries);
  - every `likely` command that runs a model (`likely-cli/tests/cli.rs`): `logits`, `ppl`,
    `bench`, `fingerprint`, `trace`.
- **Tokenizer:** unit tests without a model (byte map, classes, pre-tokenizer, BPE on a tiny
  vocabulary); the tiny model's tokenizer against llama.cpp's tokens for the text behind
  `tiny.n32.inputs.npy`; then the vectors on the real vocabulary: pieces and ids against HF, and
  detokenizing gives back the input bytes, less those no token has.
- **API, on the tiny test model** (`likely-engine/tests/codec.rs`, without `validation`, natively
  and under wasmtime): golden coder fingerprints for two fixed addresses (one ends at end-of-text,
  one at a cap of 256); a random address's shortest address, and the address with zeros appended,
  decode to the same document; find then decode gives the text back, and find's address is the
  document's shortest; any `step` chunk size gives the same address; the empty text and address;
  the cap (a text of exactly cap tokens gets no end-of-text and decodes back, one more is
  `TooLong`); bad caps, bad files and a tokenizer we can't read refused; idle slots; two decoders and an encoder stepped in
  turn give what each gives alone, and (natively) slots moved to two threads after their model is
  dropped. The CLI's `decode` and `encode`: round trip, stdin, `--tokens`, `--cap`, and errors.
- **Streaming load** (`likely-engine/tests/load.rs`, natively and under wasmtime): the tiny model
  loaded in chunks of several sizes (1 byte, around SHA-256's 64-byte block, the whole file) gives
  its bytes and its SHA-256, and opens; FIPS 180-2's two-block SHA-256 vector; a short load and an
  allocation too large are errors. The CLI's `info` prints the hash.
- **Real model** (`likely-engine/tests/real.rs`, ignored by default; the GGUF streamed in by
  `engine/testdata/weights.rs`, its SHA-256 checked against the one `editions/dev.toml` pins): natively and under wasmtime, scalar and SIMD128: golden coder fingerprints for
  two fixed addresses (a text's, which ends at end-of-text, and a random one, which runs to a cap
  of 64); round trips through find and decode (empty, English, Unicode,
  gibberish, and a text exactly at the cap); batched logits against one-token steps, bit for bit,
  at batch sizes 1, 2, 7 and 16, where the matrices take several
  tiles per batch.
- **Logit fingerprints** (`likely-engine-validation/tests/fingerprints.rs`, ignored by default,
  the GGUF as above): golden values over 256, 1,024 and 4,096 greedy steps, natively and under
  wasmtime, scalar and SIMD128. CI skips the 4,096 one (minutes under wasmtime); run it locally.
- **Against llama.cpp** (`likely-engine-validation/tests/reference.rs`, local only: `test =
  false`, since it needs the reference files and the F32 GGUF): the spike's criteria 1–3
  ([records/engine-spike.md](../records/engine-spike.md#criteria)) on fewer tokens. The F32 path
  against llama.cpp's F32 dumps, 128 positions per slice: top-1 differs only at near-ties, max
  |Δlogit| ≤ 1e-3. The Q8_0 path over the dumps (512 per slice): KL to llama.cpp's F32 run within
  10% of llama.cpp's own Q8_0 run's, top-1 differs from that run only at near-ties. Token 0's
  trace: every tensor within 1e-6 (relative) of llama.cpp's up to the first Q8_0 rounding that
  differs, which is a near-tie. `ppl` on the first chunk of 4,096 per slice within 0.005
  bits/token of llama-perplexity's (v1.1.1, Q8_0 KV cache, rotation off).
- **Drift check in CI:** the `check` job runs the ignored tests too (the real model's, the logit
  fingerprints but the 4,096 one, and the tokenizer vectors), natively and under wasmtime, on the 135M Q8_0 GGUF from R2
  (`LIKELY_R2_URL`, a repository variable), cached; when it runs:
  [.github/workflows/engine.yml](../../.github/workflows/engine.yml). An intended change to the
  numerics updates the golden values in the same commit. Why:
  [0033](../decisions/0033-drift-check-in-test-steps.md).
- **Everywhere the same** (Status: planned (Phase 3)): the golden fingerprints natively, in Node
  and in headless Chrome and Firefox in CI (Safari by hand; Playwright's WebKit helps but isn't
  Safari).
- **After the freeze:** the published vectors and the native CLI let anyone check an address
  offline.
