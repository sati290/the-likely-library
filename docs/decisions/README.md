# Decisions

Architecture decision records: why each choice in effect was made and what was rejected. Read the
ones for the topic you're changing. Plans, and the decisions still open, are in
[tasks/](../tasks/TEMPLATE.md), indexed by [ROADMAP.md](../ROADMAP.md).

## Rules

- One file per decision, `NNNN-short-slug.md`, from [TEMPLATE.md](TEMPLATE.md), and a row in the
  table below. Numbered when accepted, in that order.
- Status is accepted or superseded. An ADR is written when its decision takes effect: when it is
  built, or, for a policy with no code, when it is adopted. Until then it is discussed in its task
  file ([0040](0040-docs-code-adrs-tasks.md)). The proposed ADRs below predate that rule and move
  into task files with [the docs restructure](../tasks/docs-restructure.md).
- An accepted ADR isn't rewritten. A change of mind gets a new ADR that supersedes it, and the old
  one changes only its status line. Before `v1`, small corrections may still be made in place.
- A rejected idea with no ADR of its own goes under the closest ADR's **Rejected** list.
- Measurements stay in [records/](../records/README.md); an ADR states the decided value and links
  the evidence.

## Index

| # | Decision | Topic | Status |
|---|---|---|---|
| [0001](0001-base32-address.md) | Base32 addresses with implicit trailing zeros | library | accepted |
| [0002](0002-token-id-order.md) | Sub-intervals in token-id order, no browsing order | library | accepted |
| [0003](0003-find-standard-tokenization.md) | Find encodes the standard tokenization | library | accepted |
| [0004](0004-pages-and-url.md) | 256-token pages, no page in the URL, deep links deferred | library | proposed |
| [0005](0005-prefetch-one-page.md) | Prefetch one page ahead only | library | proposed |
| [0006](0006-exact-bigint-coder.md) | Exact bigint coder, keeping the POC's algorithm, not bound to `coder.js` | coder | accepted |
| [0007](0007-coder-exp-and-frequencies.md) | Our own f64 `exp`, a frequency floor of 1, totals up to 2²⁴ | coder | accepted |
| [0008](0008-shortest-address-one-step.md) | The shortest address in one step | coder | accepted |
| [0009](0009-fixed-operation-order.md) | Fixed operation order; no FMA, relaxed SIMD or split reductions | editions | accepted |
| [0010](0010-batching-safe.md) | Batching safe by construction | editions | accepted |
| [0011](0011-no-numerics-in-typescript.md) | No numerics in TypeScript | editions | proposed |
| [0012](0012-editions.md) | What defines an edition, the freeze, the unsupported-edition fallback | editions | proposed |
| [0013](0013-immutable-r2-keys.md) | Immutable, hash-named, locked R2 keys | editions | accepted |
| [0014](0014-smollm2-135m-q8-0.md) | SmolLM2-135M, Q8_0, context 4,096 | model | accepted |
| [0015](0015-gguf-built-by-us.md) | GGUFs built by us, standard ggml types, pinned metadata | model | accepted |
| [0016](0016-ggml-quantization-no-kv-rotation.md) | ggml's quantization scheme, without KV rotation | model | accepted |
| [0017](0017-own-tokenizer.md) | Our own tokenizer, on Unicode 16, dropping bytes no token has | model | accepted |
| [0018](0018-locked-env-and-downloads.md) | A locked uv environment and Xet downloads | model | accepted |
| [0019](0019-own-rust-engine.md) | Our own Rust engine | engine | accepted |
| [0020](0020-wasm-single-thread.md) | WASM stays single-threaded | engine | superseded by 0037 |
| [0021](0021-kv-cache-in-place.md) | KV cache in WASM memory, appended in place | engine | accepted |
| [0022](0022-thin-api-owned-slots.md) | A thin API with owned slots | engine | accepted |
| [0023](0023-npy-reference-files.md) | `.npy` reference files | engine | accepted |
| [0024](0024-tiny-test-model.md) | A tiny test model in the repo | engine | accepted |
| [0025](0025-own-code-vs-crates.md) | Our own code where a crate can't give what an edition needs | engine | accepted |
| [0026](0026-memory-budget.md) | A 200 MB budget, one KV slot, allocated once | engine | proposed |
| [0027](0027-cloudflare-workers-r2.md) | Cloudflare Workers with static assets, R2 on the same origin, COOP/COEP | hosting | proposed |
| [0028](0028-cloudflare-py.md) | `cloudflare.py` for the buckets | hosting | accepted |
| [0029](0029-r2-url-out-of-repo.md) | R2's URL and keys kept out of the repo | hosting | accepted |
| [0030](0030-typescript-vite.md) | TypeScript + Vite, no UI framework | hosting | proposed |
| [0031](0031-no-prettier.md) | No Prettier for now | hosting | accepted |
| [0032](0032-rolling-context.md) | Rolling context: a rolling KV cache with one attention sink | engine | proposed |
| [0033](0033-drift-check-in-test-steps.md) | The drift check runs in CI's existing test steps | engine | accepted |
| [0034](0034-streaming-load-sha2.md) | Streaming load in the engine, hashed with the `sha2` crate | engine | superseded by 0036 |
| [0035](0035-no-unsafe-engine.md) | No `unsafe` in the engine | engine | accepted |
| [0036](0036-load-caller-buffer.md) | Streaming load into the caller's buffer, hashed with the `sha2` crate | engine | accepted |
| [0037](0037-one-thread.md) | One thread, natively too: no `Parallel`, no rayon | engine | accepted |
| [0038](0038-f16-table-static.md) | The f16 table as a static, built at compile time | engine | accepted |
| [0039](0039-validation-crate.md) | The validation tools in a crate of their own; `validation` only gates | engine | accepted |
| [0040](0040-docs-code-adrs-tasks.md) | Docs: code says how, ADRs say why, task files hold the plan | docs | accepted |
