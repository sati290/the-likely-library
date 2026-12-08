# Determinism and editions

The rules that make every platform give the same bits, and what an edition is: everything that
defines the library, frozen once its first address is shared.

## Determinism rules

The engine's exact arithmetic *is* the library: a different kernel, reduction order or library
version gives different logits and re-addresses every document. So the numerics are ours, end to
end, in one Rust engine. Why: [0009](../decisions/0009-fixed-operation-order.md).

- **Plain WASM float maths is deterministic across machines** (IEEE-754, round-to-nearest, fixed
  SIMD128 semantics; only NaN bit patterns may vary, and none reach the coder). The engine avoids
  what breaks it: FMA contraction, relaxed SIMD (`relaxed_madd`, `relaxed_dot`), reductions split
  across threads, and libraries that pick code paths per CPU.
- **Fixed operation order everywhere,** including softmax, RMSNorm and every dot product (the
  order itself: [engine.md#kernels-and-operation-order](engine.md#kernels-and-operation-order)).
  Our own `exp`, `sin` and `cos`: no libm on the coding path.
- **One thread** today ([0037](../decisions/0037-one-thread.md)). Threads, if they come back, split
  matrix multiplies by output row and attention by head only, so each dot product is still done by
  one thread in a fixed order. Results are then identical for any thread count.
- **Batching is safe by construction,** so find runs batched. Nothing in
  the forward pass mixes tokens except attention: activations are quantized per row, and RMSNorm,
  RoPE, SwiGLU and every dot product work on one token. A batched matrix multiply only reuses each
  weight row across the batch's tokens, with each dot product still `dot_row`'s, in its order.
  Attention stores the batch's K and V in the cache first, then token i reads positions 0..=i, the
  same quantized bytes a one-token step reads. A test checks batched logits against one-token
  steps, bit for bit. Why: [0010](../decisions/0010-batching-safe.md).
- **No numerics in TypeScript.** Coder, `exp`, quantization and tokenizer all live in the engine.
  Why: [0011](../decisions/0011-no-numerics-in-typescript.md).
- **The tokenizer only decides which address find returns.** Decoding never tokenizes: it turns
  each token id into that token's bytes. A tokenizer change after the freeze changes find's
  results, but never what a shared address opens.
- **Checked by fingerprints:** native, WASM outside a browser, and Chrome, Firefox and Safari must
  produce the same fingerprints ([validation.md](validation.md)).

## What an edition is

Model and weights (GGUF hash, which covers the tokenizer), engine commit (every kernel's operation
order, `exp`), coder constants, token cap. Page size is not part of it. Why:
[0012](../decisions/0012-editions.md).

- **Frozen when its first address is shared** (Phase 6, `v1`). UI can change forever; engine
  changes after the freeze mean a new edition. No address is stable before `v1`.
- **After the freeze,** a change to the engine must reproduce every `v1` golden fingerprint, or it
  is a new edition.
- **Old editions might be kept, no promises.**
- **The client checks the weights' hash** after download.

## Editions in links

Status: planned (Phase 6).

Links carry the edition: `#e=v1&a=<address>` ([library.md#url](library.md#url)). A supported
edition is served with its own engine and weights. An unsupported one opens the address in the
current edition with a warning that the page differs from what was shared, and the URL switches to
the current edition, so sharing it again is consistent. Until then the URL carries `e=dev`.

## Where editions live

Each edition's GGUF and engine `.wasm` sit in R2 under immutable, hash-named keys
(`<edition>/<sha256>.gguf`), apart from app deploys; an app deploy can't change them. An old
edition's engine is served for as long as the app still speaks its worker protocol. An indefinite
R2 bucket lock on the whole bucket stops any object being overwritten or deleted. Keys and buckets:
[hosting.md#r2](hosting.md#r2). Why: [0013](../decisions/0013-immutable-r2-keys.md).
