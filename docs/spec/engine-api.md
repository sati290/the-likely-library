# The engine API and worker

What the engine (`engine/`) offers its callers: loading, the model, decoder and encoder slots, errors,
the `validation` feature, and the worker protocol. How it computes: [engine.md](engine.md).

## API

Every object owns what it uses, so nothing can be paired with the wrong thing and no call checks
that it matches. The document rules ([library.md#mapping](library.md#mapping)) live in the engine,
so the CLI and the app share them. Pages are the app's business, not the engine's. Why:
[0022](../decisions/0022-thin-api-owned-slots.md).

- **`Load`**: the GGUF streamed in ([model.md#gguf](model.md#gguf), streaming load).
  `Load::new(buf)` takes the file's buffer, allocated once by the caller (`buf.len()` is the
  file's length); each chunk is
  written into `spare()` (the part not loaded yet) and marked with `filled(n)`; `finish()` returns
  them as `Loaded` (`bytes`, `sha256`, `sha256_hex()`), or `Error::File` if fewer came than `len`. The caller compares the hash
  and passes `bytes` to `open`.
- **`open(bytes) -> Box<dyn Model>`**: the one place a path is chosen, from the GGUF's token
  embedding: Q8_0, or F32 (only with `validation`; without it an F32 file is
  `Error::Unsupported`). The paths themselves (`Q8Model`, `F32Model`) are private. The weights
  borrow the buffer (lifetime `'a`), never copied.
- **`Model`**: the weights and the tokenizer, never changed after loading. A cheap handle (an
  `Arc`) inside, so everything it makes holds the weights and stays valid after the model value is
  dropped. `name()` (`Q8_0` or `F32`), and the two kinds of slot, `decoder(cap)` and
  `encoder(cap)`: each with its own KV cache for `cap` tokens (allocated then, once), frequency
  table and interval, so none affects another and any number can run, interleaved or on several
  threads. `cap` is per slot (`CAP` = 4,096 for the edition); 0 or past `llama.context_length` is
  `Error::Cap`. The trait is sealed. A slot gets the tokenizer through its own state, which holds
  the model's handle.
- **`Decoder`** (address → document): `start(address)`, then `next()` (it is an `Iterator` of
  tokens) until it returns `None`.
  Each call runs one token and returns it: id, and `freq` / `total` as the coder saw them;
  `bytes(id)` gives its bytes (bits = log₂(total / freq), left to the caller). Token 0 is run
  first; the model choosing end-of-text ends the document, and it is returned too (no bytes; its
  cost is part of the address); so does the cap's last token, so the KV cache never needs more than
  cap positions. Then `end()` (`Eot` or `Cap`), `shortest()` and `fingerprint()` (the coder
  fingerprint). Control tokens other than end-of-text (ids 1–16) give their text.
- **`Encoder`** (text → address, find): `start(text)` tokenizes the text and appends end-of-text
  unless it has cap tokens; more is `Error::TooLong { tokens }`. Then `step(max)` codes up to
  `max` tokens per call, in batches of up to 16 ([engine.md#forward-pass](engine.md#forward-pass)), so the worker can
  report progress (`progress()`) and stop between calls.
  The last call returns `Found`: the shortest address, the token count, and `dropped` if bytes no
  token has were left out.
- **`Error`**: `File` (not a GGUF we read, or a short load),
  `Unsupported` (a model we can't run, a tokenizer we can't read included), `Cap`, `TooLong { tokens }`. No parser detail; `likely info` shows it.
- **`validation` feature** (`likely-engine-validation`, the CLI, the tests, the bench build;
  never the app's WASM): it only makes these available, and nothing else depends on it. The F32
  path; `Model::state(max_ctx)`, the raw forward pass as a `State` (`step(token) -> logits`,
  `reset`, `step_traced` on the Q8_0 path for `likely trace`), and `Model::batched_state(max_ctx,
  batch)`, whose `step_batch(tokens)` returns one row of logits per token; `Model::cfg`; `Model::tokenizer()`;
  `fingerprint`; and the `gguf` module. Decoders and encoders run on the same states inside, as
  `Box<dyn State>`: one virtual call per token; the forward pass stays monomorphized within each
  path.

## Worker

Status: planned (Phase 3).

The engine runs in a Web Worker, on the `wasm-bindgen` build without the `validation` feature, with
a pull-based protocol: `load` (progress), `open(addr)`, `next` (streams `{bytes, bits}` per token),
`stop`, `find(text)`, `selftest`. The UI thread never blocks.
