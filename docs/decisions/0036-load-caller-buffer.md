# 0036. Streaming load into the caller's buffer, hashed with the `sha2` crate

Status: accepted (2026-12-08) · Topic: engine · Supersedes: [0034](0034-streaming-load-sha2.md) · Superseded by: —

**Decision:** the engine's `Load` streams the GGUF into one buffer of the file's length, which the
caller allocates once and hands over. It takes the bytes in chunks written straight into that
buffer, and hashes each chunk with SHA-256 from RustCrypto's `sha2` crate (`no_std`, no default
features) as it lands. It returns the hash; the caller compares it with the one it expects. The
WASM build allocates with `alloc_zeroed`; natively, `vec![0; len]`. Spec:
[model.md#gguf](0036-load-caller-buffer.md).

**Why:**
- The file is never held twice ([the memory budget](../roadmap.md#3-wasm-and-worker)): in WASM, JS copies each chunk of
  the download into WASM memory and drops it.
- One code path natively and in WASM, so the CLI and the tests exercise the app's load.
- The caller allocates. Zeroed pages come free from the allocator, which takes `unsafe`, and the
  engine has none ([0035](0035-no-unsafe-engine.md)); allocating in the engine without it would write
  all 145 MB once. A failed allocation is also the caller's to report: in the app, on the boot
  screen.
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
- **The engine allocating the buffer** (0034): with `alloc_zeroed` it needs `unsafe`; with
  `try_reserve_exact` and `resize`, it writes every byte once before the file overwrites them.
- **WebCrypto's `crypto.subtle.digest`:** it takes the whole buffer at once, with no streaming
  API, so the file would be hashed after the fact from a second copy, or by reading WASM memory
  back in one pass after the download.
- **Our own SHA-256:** about 100 lines that the crate already gets right, with nothing an edition
  needs that it lacks.
- **A JS SHA-256 library hashing chunks before they're copied in:** a second implementation the
  native side doesn't share, and slower than WASM.
