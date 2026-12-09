# 0034. Streaming load in the engine, hashed with the `sha2` crate

Status: superseded by [0036](0036-load-caller-buffer.md) · Topic: engine · Supersedes: — · Superseded by: [0036](0036-load-caller-buffer.md)

**Decision:** the engine owns the load (`Load`): it allocates the GGUF's buffer once, takes the
bytes in chunks written straight into that buffer, and hashes each chunk with SHA-256 from
RustCrypto's `sha2` crate (`no_std`, no default features) as it lands. It returns the hash; the
caller compares it with the one it expects. Spec: [model.md#gguf](0036-load-caller-buffer.md).

**Why:**
- The file is never held twice ([the memory budget](../roadmap.md#3-wasm-and-worker)): in WASM, JS copies each chunk of
  the download into WASM memory and drops it.
- One code path natively and in WASM, so the CLI and the tests exercise the app's load.
- SHA-256 is a standard with fixed bits, so a crate gives exactly what an edition needs
  ([0025](0025-own-code-vs-crates.md)). `sha2` 0.11 brings seven small crates (and `libc` natively on some targets) and no proc
  macros.
- Fast enough: natively 145 MB loads and hashes in about 0.1 s; in WASM (Deno, from memory) the
  whole load, hash and parse included, takes about 0.3 s after compilation, small next to the
  download.
- The caller compares the hash, since only it knows which one to expect: the app from the
  edition (R2 keys are `<edition>/<sha256>.gguf`), the tests from `editions/dev.toml`; the CLI
  takes any GGUF and prints it.

**Rejected:**
- **WebCrypto's `crypto.subtle.digest`:** it takes the whole buffer at once, with no streaming
  API, so the file would be hashed after the fact from a second copy, or by reading WASM memory
  back in one pass after the download.
- **Our own SHA-256:** about 100 lines that the crate already gets right, with nothing an edition
  needs that it lacks.
- **A JS SHA-256 library hashing chunks before they're copied in:** a second implementation the
  native side doesn't share, and slower than WASM.
