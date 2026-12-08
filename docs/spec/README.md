# Specs

How the library works, built and planned, with no rationale (that's in
[decisions/](../decisions/README.md)). A section not built yet starts with
`Status: planned (Phase N)`.

- [overview.md](overview.md): read first for anything that crosses components; the components, the contracts between them, the flows.
- [library.md](library.md): changing what an address means, find, pages, navigation, the URL, or rolling context (documents past 4,096 tokens).
- [coder.md](coder.md): changing the coder, its constants, the address text or the fingerprint.
- [editions.md](editions.md): anything that could change the numerics; what an edition pins and how links carry it.
- [model.md](model.md): the model's shape, the GGUF, the tokenizer, or building and publishing the weights.
- [engine.md](engine.md): the crates, forward pass, kernels, KV cache, the rolling KV cache, memory or the WASM build.
- [engine-api.md](engine-api.md): the engine API (`Load`, `open`, `Model`, `Decoder`, `Encoder`, `Error`, the `validation` feature) or the worker protocol.
- [validation.md](validation.md): the validation tools, reference files, the tiny test model and the test inventory.
- [hosting.md](hosting.md): Cloudflare, the R2 buckets, and the front-end stack.
