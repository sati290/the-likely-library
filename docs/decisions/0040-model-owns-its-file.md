# 0040. The model owns its GGUF file, and the load gives the model

Status: accepted (2026-12-09) · Topic: engine · Supersedes: —

**Decision:** a `Model` owns the GGUF file's bytes and their SHA-256, and has no lifetime.
`Loader::finish` opens the loaded file and returns the model; `open(Vec<u8>)` does the same for
bytes already in memory. The weights are kept as places in the file (offset and length) and sliced
from it when a kernel runs, never copied. The buffer is still the caller's allocation
([0036](0036-load-caller-buffer.md)), moved into the model.

**Why:**
- `wasm-bindgen` can't export a type with a lifetime. A `Model<'a>` that borrows the file needed
  the buffer leaked to make it `'static`, so a load that failed to open kept 145 MB.
- Rust can't hold a buffer and borrows of it in one value without `unsafe`, which the engine
  doesn't use ([0035](0035-no-unsafe-engine.md)). Owning the buffer is what lets the load end in a model.
- One step fewer for every caller: load, then decoders and encoders. The hash travels with the
  model, so the edition check reads it from there.
- Slicing on use costs one bounds check per matrix, nothing next to the matrix multiply. The
  numerics don't change: every golden fingerprint holds.

**Rejected:**
- **The model borrowing the file** (as before): the leak, the lifetime through `Model`, `Decoder`
  and `Encoder`, and two steps (finish, then open) for every caller.
- **A reference-counted buffer shared by the caller and the model:** the caller has no use for the
  bytes once the model has them. The validation build reads them back through `Model::file`.
- **Copying the weights out of the file:** 145 MB twice at load, past the memory budget.
