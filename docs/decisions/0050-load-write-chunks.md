# 0050. The load copies each chunk in with `write`, natively and in WASM

Status: accepted (2026-12-10) · Topic: engine · Supersedes: [0036](0036-load-caller-buffer.md) · Superseded by: —

**Decision:** the engine's `Loader` takes the GGUF in chunks through `write(&[u8])`, which copies
each one after the last into the buffer of the file's length and hashes it with the `sha2` crate.
The WASM API is the same `write(chunk)`: wasm-bindgen copies the chunk into WASM memory and the
loader copies it into place. Everything else is kept from 0036: the caller allocates the buffer
once (in WASM with `alloc_zeroed`, outside the engine), streams the file into it, and compares the
hash the model keeps with the edition's.

**Why:**
- One API natively and in WASM, and a plain one: no window into the buffer to write through and
  then mark as filled.
- The file is still never held twice. Each chunk passes through one temporary allocation, which
  the allocator reuses: loading 145 MiB in chunks of up to 1 MiB grows WASM memory by the file and
  1.25 MiB more (the app's engine test checks it stays within 2 MiB).
- The extra copy of 145 MB costs tens of milliseconds, small next to the download.

**Rejected:**
- **`spare` and `filled`** (0036's API): JS writes each chunk straight into a view of WASM memory,
  saving the copy, but the view is only valid until memory grows, so the API hands JS a raw window
  it must not hold, and needs `unsafe` (`Uint8Array::view`) or a pointer passed to JS.
- **`write` in WASM over `spare`/`filled` in the engine:** two shapes for the same load, the
  engine's kept for a caller that doesn't use it.
