# Decisions

Architecture decision records: why each choice was made and what was rejected. Read the ones for
the topic you're changing; architecture.md and the code link the ones that shape them.

## Rules

- One file per decision, `NNNN-short-slug.md`, numbered in creation order, from
  [TEMPLATE.md](TEMPLATE.md), and a row in the table below.
- Status is accepted or superseded. A choice not made yet isn't an ADR: it sits under **To decide**
  in the roadmap task (or brief) that has to make it. Once it's made, it becomes an ADR if it's
  significant, whether or not it's built yet, and leaves **To decide**; otherwise it goes with the
  brief.
- A change of mind gets a new ADR that supersedes the old one, whose status line then says so.
  Studies in [research/](../research/README.md) that only the old ADR relied on are deleted.
- Rejected alternatives go under **Rejected** in the ADR that rejects them, when it's written.
- Measurements stay in [research/README.md](../research/README.md); an ADR states the decided value and links
  the evidence.

## Index

| # | Decision | Topic | Status |
|---|---|---|---|
| [0001](0001-base32-address.md) | Base32 addresses with implicit trailing zeros | library | accepted |
| [0002](0002-token-id-order.md) | Sub-intervals in token-id order, no browsing order | library | accepted |
| [0003](0003-find-standard-tokenization.md) | Find encodes the standard tokenization | library | accepted |
| [0006](0006-exact-bigint-coder.md) | Exact bigint coder, keeping the POC's algorithm, not bound to `coder.js` | coder | accepted |
| [0007](0007-coder-exp-and-frequencies.md) | Our own f64 `exp`, a frequency floor of 1, totals up to 2²⁴ | coder | accepted |
| [0008](0008-shortest-address-one-step.md) | The shortest address in one step | coder | accepted |
| [0009](0009-fixed-operation-order.md) | Fixed operation order; no FMA, relaxed SIMD or split reductions | editions | accepted |
| [0010](0010-batching-safe.md) | Batching safe by construction | editions | accepted |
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
| [0028](0028-cloudflare-py.md) | `cloudflare.py` for the buckets | hosting | accepted |
| [0029](0029-r2-url-out-of-repo.md) | R2's URL and keys kept out of the repo | hosting | accepted |
| [0031](0031-no-prettier.md) | No Prettier for now | hosting | accepted |
| [0033](0033-drift-check-in-test-steps.md) | The drift check runs in CI's existing test steps | engine | accepted |
| [0034](0034-streaming-load-sha2.md) | Streaming load in the engine, hashed with the `sha2` crate | engine | superseded by 0036 |
| [0035](0035-no-unsafe-engine.md) | No `unsafe` in the engine | engine | accepted |
| [0036](0036-load-caller-buffer.md) | Streaming load into the caller's buffer, hashed with the `sha2` crate | engine | superseded by 0050 |
| [0037](0037-one-thread.md) | One thread, natively too: no `Parallel`, no rayon | engine | accepted |
| [0038](0038-f16-table-static.md) | The f16 table as a static, built at compile time | engine | accepted |
| [0039](0039-validation-crate.md) | The validation tools in a crate of their own; `validation` only gates | engine | accepted |
| [0040](0040-model-owns-its-file.md) | The model owns its GGUF file, and the load gives the model | engine | accepted |
| [0041](0041-one-worker-same-origin.md) | One Worker, R2 on the same origin, cross-origin isolated | hosting | accepted |
| [0042](0042-failed-load-new-instance.md) | A failed load retries in a new WASM instance | engine | superseded by 0052 |
| [0043](0043-memory-200-to-300-mb.md) | Peak memory 200–300 MB, near the low end, allocated once | engine | superseded by 0049 |
| [0044](0044-wasm-simd128-only.md) | The browser's WASM is SIMD128 only, set in the repo | engine | accepted |
| [0045](0045-app-typescript-vite.md) | The app: TypeScript + Vite, no UI framework | hosting | accepted |
| [0046](0046-cloudflare-vite-plugin.md) | The Cloudflare Vite plugin, with `cloudflare.config.ts` | hosting | accepted |
| [0047](0047-engine-wasm-and-glue-per-edition.md) | An edition's engine is its `.wasm` and glue in R2; the app is typed by the `.d.ts` | editions | accepted |
| [0048](0048-deployed-site-on-v1-rc-editions.md) | Before `v1`, the deployed site runs `v1-rcN` editions; `dev` stays local | editions | accepted |
| [0049](0049-find-slot-on-demand.md) | Separate slots for open and find; find's made on first use | engine | accepted |
| [0050](0050-load-write-chunks.md) | The load copies each chunk in with `write`, natively and in WASM | engine | accepted |
| [0051](0051-worker-protocol.md) | The worker protocol: pulled by count, one job at a time | engine | accepted |
| [0052](0052-only-find-slot-fallible.md) | Only find's slot fails softly; any other failure gets a new worker | engine | accepted |
| [0053](0053-one-command-cuts-an-edition.md) | One command cuts an edition; the app bundles its record; `.env.deploy` names the deployed one | editions | accepted |
| [0054](0054-app-dev-on-the-deployed-edition.md) | App work runs on the deployed edition, its files from the deployed site | hosting | accepted |
| [0055](0055-gguf-in-cache-api.md) | The GGUF kept in the Cache API, written while it loads | hosting | accepted |
| [0056](0056-random-job.md) | A random document is a job of its own, drawn in the worker | engine | accepted |
| [0057](0057-retry-does-again-what-failed.md) | The error screen's retry does again what failed | hosting | superseded by 0064 |
| [0058](0058-url-fragment-edition-address.md) | The URL is `#e=<edition>&a=<address>`, in the fragment, with no page | library | accepted |
| [0059](0059-no-prefetch.md) | No prefetch: a page is retrieved when asked, shown as it arrives | hosting | accepted |
| [0060](0060-self-test-in-the-open-documents-decoder.md) | The self-test decodes in the open document's decoder | hosting | accepted |
| [0061](0061-fonts-bundled-from-fontsource.md) | Fonts bundled from Fontsource, served with the app | hosting | accepted |
| [0062](0062-pr-previews-on-the-deployed-edition.md) | PR previews on the deployed edition; dev stays local | hosting | accepted |
| [0063](0063-scroll-by-rows-with-a-tui-scrollbar.md) | What doesn't fit scrolls by whole rows, with a TUI scrollbar | hosting | accepted |
| [0064](0064-error-popup-after-the-load.md) | After the load, an engine failure is a popup over the reader | hosting | accepted |
| [0065](0065-used-bits-of-an-address.md) | An address's used bits: the fewest whose every continuation opens its document | coder | accepted |
| [0066](0066-self-test-golden-values-in-the-record.md) | An edition's record holds its self-test's golden values, and the app checks them | editions | accepted |
