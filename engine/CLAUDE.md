# Engine

Commands and test setup: [README.md](README.md). Rules: [docs/architecture.md#determinism](../docs/architecture.md#determinism).

- Every float operation keeps its fixed order, natively and in WASM, scalar and SIMD. No FMA, relaxed SIMD or libm, and no crate that picks code paths per CPU ([0009](../docs/decisions/0009-fixed-operation-order.md), [0025](../docs/decisions/0025-own-code-vs-crates.md)).
- A SIMD kernel does the same operations lane by lane as its `scalar` version; a test checks they agree bit for bit.
- `likely-engine` is `no_std` + `alloc`, single-threaded, `#![forbid(unsafe_code)]`. The `validation` feature only makes things available: nothing else may depend on it ([0039](../docs/decisions/0039-validation-crate.md)).
- The doc comments are the spec: when behaviour changes, update the comment with it.
- Golden values (fingerprints in `tests/`) change only with the numerics, the coder or the weights. Update them in the same commit, and say why in the commit message.
