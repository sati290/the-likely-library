# The Likely Library: implementation roadmap

From the POC to the real app. The POC settled what the library *is* (the mapping, determinism rules,
paging) and how it *looks* (`design/`). What's left is a new engine, the app on top of it, and a
first edition that never changes once published.

This file is the plan: phases, tasks, gates and open questions. How things work and why is in
[DESIGN.md](DESIGN.md); the engine's internals in [ENGINE.md](ENGINE.md); the screen and every
state in [design/UI.md](design/UI.md).

## The rules that shape the plan

**An edition is frozen the moment its first address is shared** (what defines one: DESIGN.md,
*Determinism and editions*). So the plan front-loads everything that touches numerics, proves it
bit-identical across platforms, and only then builds UI on top. UI work can change forever; engine
work after the freeze means a new edition.

**Prefer standards** (file formats, conventions, tools) throughout the pipeline, unless they
carry a significant runtime performance or implementation cost. Example: weights as GGUF with
standard ggml types, rather than a format of our own.

**A toy first and foremost.** No long-term promises: old editions may or may not stay available,
and until `v1` no address is stable (POC and development addresses can break at any time).

**The full loop works before any design.** An unstyled app (plain HTML, no CSS) runs the real
engine, from the real hosting, end to end, before the CRT look is touched.

## Phases at a glance

| # | Phase | Ends with | Gate | |
|---|---|---|---|---|
| 0 | Decisions and setup | Licenses, engine workspace, weights source | — | ✅ |
| 0.5 | Model and quantization | Model + GGUF chosen with llama.cpp's tools: 135M Q8_0, context 4,096 | **Choice made** | ✅ |
| 1 | Engine spike | Go / no-go on our own Rust engine: **go** | **Go/no-go** | ✅ |
| 2 | Engine core | Native CLI that decodes and encodes, test vectors | Tests green natively | |
| 2.5 | Cloudflare skeleton | Worker + R2 serving the 145 MB GGUF with the right headers | — | |
| 3 | WASM and worker | Engine in a Web Worker, bit-identical to native | **Cross-browser identical** | |
| 4 | Bare app | Full loop in an unstyled page, deployed to Cloudflare | **Full loop works** | |
| 5 | App: design | The `design/` states on top of the bare app | — | |
| 6 | Edition freeze | `v1` constants fixed, weights and engine in R2, vectors published | **Freeze** | |
| 7 | App: the rest | Bands, settings, self-test entry, a11y, swipe | — | |
| 8 | Launch | Public site | — | |
| 9 | Deep links (maybe) | `&p=` links with a loading bar; very low priority | — | |
| 10 | Rolling context | Documents past 4,096 tokens, every `v1` address unchanged | — | |

## 0. Decisions and setup ✅

- [x] **License files**: `LICENSE-MIT` and `LICENSE-APACHE` at the root (dual MIT OR
  Apache-2.0, the Rust convention). `THIRD_PARTY_NOTICES` credits SmolLM2 (Apache-2.0), ggml
  (MIT, needed if engine code is ported from it), the fonts (OFL 1.1, bundled unmodified; check
  the Reserved Font Name before subsetting) and the crates (generated with `cargo about` once
  there are any). No GPL dependencies; check the GGUF loader crate's license when picking it.
- [x] **Repo layout** (DESIGN.md, *Stack and hosting*): `poc/`, `docs/` and `engine/` done. `app/`
  waits for Phase 4: the first phases are engine-only.
- [x] **Engine toolchain**: a Cargo workspace in `engine/` with one crate, `likely-engine`
  (`no_std`); Rust pinned in `engine/rust-toolchain.toml` with the `wasm32-unknown-unknown`
  target. `wasm-bindgen` joins in Phase 3.
- [x] **Weights source** (DESIGN.md, *Model and weights*): all the candidates (135M and
  360M, Q8_0, Q5_0 and Q4_0) made by us from HuggingFaceTB's base safetensors at pinned commits, with
  llama.cpp `v1.1.1`: f32 GGUF, then `llama-quantize` with the tied embedding pinned to Q8_0.
  Rebuilds give the same SHA-256. The published GGUFs (checked 2026-12) were rejected as sources:

  | Repo | Files | Notes |
  |---|---|---|
  | `ggml-org/SmolLM2-135M-GGUF` | BF16, Q8_0 (145 MB), Q4_K_M | The llama.cpp project's own. **135M only.** Kept as a cross-check. |
  | `QuantFactory/SmolLM2-{135M,360M}-GGUF` | Q2_K…Q8_0, incl. Q4_0 | Third party (2024), sloppy metadata |
  | `mradermacher/SmolLM2-{135M,360M}-GGUF` | Q8_0, K-quants, f16 | Third party (2025), no Q4_0 |

- [x] **Edition record and fetch script**: `editions/dev.toml` and `tools/weights.py`
  (`tools/README.md`): `build [--edition E] [NAME…]` lazily sets up llama.cpp, the locked tools
  venv (`tools/uv.lock`) and llama.cpp's tools, fetches the sources and builds the GGUFs, into the git-ignored `.cache/`. Until the R2 upload (Phase 2) the sources come from Hugging Face; from then on, the GGUF
  also lives in public R2 and the source safetensors in a private R2 archive.

## 0.5. Model and quantization choice (llama.cpp's tools) ✅

Decide the model and GGUF *before* the engine, so the engine implements only the ggml types that
GGUF uses (plus an F32 path, native only). Each edition is pinned to its own engine
build, which implements only its own edition's ggml types (a Q5_0 or Q4_0 edition still needs
Q8_0 for the embedding and the activations).

- [x] **How: llama.cpp's own tools on the candidate GGUFs**, no simulation of our own. Our engine
  adopts ggml's whole quantization scheme (weights, activations, KV), so llama.cpp measures what
  the engine will do, up to float summation order.
- [x] **Measurements** (`tools/measure.py`, results and reading in
  [MODEL-CHOICE.md](MODEL-CHOICE.md)):
  - **Bits per token on a varied text corpus** (wiki, fiction, code): `llama-perplexity` at
    context 4,096, bits/token = log₂(perplexity). Not just a quality proxy: it *is* the library's
    measure, the average address length per token. Again at context 512, for first pages, and
    for 135M Q8_0 from 1,024 to the trained 8,192 (360M Q5_0 at 2,048).
  - **KV cache:** Q8_0 vs f16, both with flash attention: Q8_0 costs at most +0.002 bits/token.
  - **Random samples at temperature 1** from token 0, read by eye, and whole random documents to
    the cap (sampled through llama.cpp's C API: `llama-completion` can't start at token 0).
  - Peak memory: GGUF size + one KV slot at 4,096.
  - **K-quants** checked and dropped: Q4_K_M ends up mostly Q5_0 (DESIGN.md, *Model and
    weights*).
- [x] **Candidates:** 135M and 360M, each Q8_0, Q5_0 and Q4_0 (Q5_0 added once Q4_0 measured that
  costly), our own files (`editions/dev.toml`), the tied embedding Q8_0 in all of them. Peak is
  before scratch buffers (DESIGN.md, *Memory*):

  | Model / weights | Bits/token | Weights | KV | Peak |
  |---|---:|---:|---:|---:|
  | 135M Q8_0 | 3.216 | 145 MB | 50 MB | ~195 MB |
  | 135M Q5_0 | 3.290 | 105 MB | 50 MB | ~155 MB |
  | 135M Q4_0 | 3.543 | 92 MB | 50 MB | ~142 MB |
  | 360M Q8_0 | 2.887 | 386 MB | 89 MB | ~476 MB |
  | 360M Q5_0 | 2.934 | 268 MB | 89 MB | ~358 MB |
  | 360M Q4_0 | 3.079 | 229 MB | 89 MB | ~318 MB |

- [x] **Pick** (2026-12-05): **135M Q8_0 at context 4,096**, chosen for size (145 MB download,
  ~195 MB peak) over 360M's 10% fewer bits per token. Memory budget set at **200 MB peak**,
  scratch included (DESIGN.md, *Memory*). The reasons and the rejected options are in
  DESIGN.md, *Model and weights*. `editions/dev.toml` still lists every candidate, so the
  measurements can be rerun.
**Speed** isn't part of this choice: it needs the real engine, and the spike measures it (its
go/no-go is about the engine, at the model chosen here).

## 1. Engine spike (go/no-go) ✅

A `runq.c`-style forward pass for SmolLM2-135M Q8_0 in Rust, checked against llama.cpp and timed in
browsers. The engine details (crates, kernels, operation order, KV layout) and the tools are in
[ENGINE.md](ENGINE.md); the go/no-go criteria, results and decision in [ENGINE-SPIKE.md](ENGINE-SPIKE.md). Parser,
kernels and forward pass, the native CLI and the WASM crate are the start of the real engine, which
later phases extend. Tokenizer and coder wait for Phase 2: the spike feeds token ids tokenized by
llama.cpp.

1. [x] **Scaffold:** `likely-cli` (native binary `likely`) and `likely-wasm` (raw
   `extern "C"` exports for now; `wasm-bindgen` joins in Phase 3) in the workspace;
   `likely-engine` gets `alloc`.
2. [x] **GGUF parser,** zero-copy, F32 and Q8_0; `likely info` lists metadata and tensors, checked
   against gguf-py's dump of both 135M files (same tensors, types, shapes, offsets and keys).
3. [x] **Validation tools:** the llama.cpp reference dumps (`tools/reference.py`), `likely logits`
   and `likely ppl`; also `likely compare`, `likely trace` and `reference.py trace`.
4. [x] **f32 reference path** (native only, F32 GGUF, scalar, f32 KV), meeting criterion 1: proves
   the architecture (RoPE mode, GQA mapping, norms) before quantization enters.
5. [x] **Q8_0 path:** activation quantization, Q8_0 matvec, Q8_0 KV cache appended in place, in
   ENGINE.md's operation order, meeting criterion 2.
6. [x] **Bits per token** on the corpus, meeting criterion 3.
7. [x] **WASM:** SIMD128 kernels (a scalar path in the same order) and the bench page
   `engine/web/`, meeting criterion 4 except for Firefox, which wasn't available: still to check.
8. [x] **Speed and memory** (criteria 5 and 6): native 1 and 4 threads, WASM 1 thread (it stays one: 4 if
   `-Zbuild-std` threads work, ENGINE.md, *WASM build*), against the POC baseline (DESIGN.md,
   *Baseline measurements*).
9. [x] **Decide** go/no-go: results and the decision in [ENGINE-SPIKE.md](ENGINE-SPIKE.md), and the
   spike's open choices (`exp` precision, RoPE angles, block order, WASM threads) settled.

**Go** when ENGINE-SPIKE.md's six criteria hold. **No-go** falls back to llama.cpp/ggml in
WASM (DESIGN.md, *Engine*). **Decided: go** (2026-12-05; ENGINE-SPIKE.md). Left over: the
Firefox fingerprint (criterion 4), at the latest with Phase 3's cross-browser CI.

## 2. Engine core

Builds on Phase 1's crates (ENGINE.md), following DESIGN.md (*Coder*, *Determinism and editions*,
*Model and weights*, *Engine*).

- [x] **Clean up the spike's code first,** before building on it: `trace` kept as a validation
  tool behind `Engine::step_traced`, `LIKELY_VERBOSE` and `Engine::allocated` gone, the FFN's own
  buffer, the f32 reference path's scratch allocated once, a `Forward` trait for both paths
  instead of the CLI's `Model` enum, `.npy` reference files instead of ad hoc formats; tests for
  what the spike only checked by hand (SIMD vs scalar kernels under wasmtime, the `likely`
  commands that need no model); `dexp` pinned by golden values from `coder.js`; crates where
  they're as good (`lexopt`; `half` and `npyz` checked and declined, with the rest: ENGINE.md,
  *Our own code, and why*); CI
  for build, lints and tests (`.github/workflows/engine.yml`).
- [ ] **R2 upload** (moved here from Phase 2.5, so CI tests the file the app will serve): our
  135M Q8_0 GGUF to a public R2 bucket under a hash-named key, with the model's license next to
  it, and the source safetensors to a private R2 archive; `tools/weights.py` fetches from R2,
  every hash still checked.
  - [x] **The buckets:** `tools/cloudflare.py` (DESIGN.md, *Stack and hosting*), an idempotent
    setup run by hand: `likely-editions` public on r2.dev, `likely-sources` private, each with
    an indefinite lock on all of it.
  - [x] **Run it** on the real account (2026-12-06): both buckets created and locked (at first
    on `editions/` and `sources/` prefixes, redundant in buckets named for them: the first upload
    was deleted and redone at the root, under whole-bucket locks; then once more, to add each
    object's descriptive metadata, which a lock won't let change in place).
  - [x] **`weights.py upload`** over the S3 API (boto3, multipart), skipping keys already there,
    with a token scoped to object writes, and **`weights.py download`**, standard library only.
    The record marks what's published (`publish = true`); R2's URL and keys stay out of the repo
    (DESIGN.md, *Stack and hosting*).
  - [x] **Run the upload** (2026-12-06): the 135M Q8_0 GGUF and its license public, the 135M
    source's 9 files archived; a second run skips all 11. `download` from r2.dev gives the
    pinned hash, served with the right type and an immutable `Cache-Control`. A delete and an
    overwrite with the upload token are refused (`ObjectLockedByBucketPolicy`).
  - [ ] **The URL as a CI variable** (`LIKELY_R2_URL`, `vars.LIKELY_R2_URL`), with the drift check below.

  Without the Worker (2.5), CI reads the bucket's `r2.dev` URL
  (rate-limited, fine with CI's cache). ggml-org's file has the same tensors, but its metadata
  differs (`tokenizer.ggml.clean_spaces`, `general.basename`), which matters for the tokenizer
  and round-trip tests below; it stays in the edition record as a cross-check only.
- [ ] **Drift check in CI** (a job added to `.github/workflows/engine.yml`): the logit fingerprint over
  256 steps natively (1 and 4 threads) and in Deno (scalar and SIMD128 builds), against a golden
  value in the repo; an intended change updates it in the same commit. The weights are our
  135M Q8_0 GGUF from R2 (above), downloaded once and cached. The real-model tests (*Tests*,
  below) join the same job, on the same cached file. A few minutes per run, mostly building.
  Optional: a 4,096-step run weekly or by hand, and a macOS ARM runner. The tiny test model's
  fingerprint is already checked by `cargo test` natively and under wasmtime (below); the
  llama.cpp comparisons on the real model (ENGINE.md, *Validation*) stay local.
- [x] **Numerics:** the coder's f64 `exp` (port of `coder.js`'s `dexp`) next to Phase 1's kernels;
  fixed reduction order, no FMA or relaxed SIMD, no per-CPU code paths.
- [x] **GGUF loader:** Phase 1's own parser is kept; the crates checked need `std`, copy, or
  bring heavy dependencies (ENGINE.md, *Our own code, and why*).
- [ ] **Batched prefill** for find, safe by construction (DESIGN.md, *Determinism and editions*):
  matrix multiplies reuse each weight row across the batch, each dot product still `dot_row`'s
  (SIMD included). **Test:** batched logits equal one-token steps bit for bit, at batch sizes 1,
  2, odd and full, and across a batch boundary. **Measure:** ms/token against batch size, to pick
  the batch size within the scratch budget (DESIGN.md, *Memory*).
- [ ] **Streaming load:** the GGUF streamed into pre-allocated memory, hashed with a streaming
  SHA-256 on the way.
- [x] **Tokenizer** from the GGUF metadata (ENGINE.md, *Tokenizer*): a hand-written
  pre-tokenizer, and Unicode tables from our own script. Its vectors come from HF `tokenizers`
  and need the real GGUF, since the tiny test model can't carry the 49k vocabulary. Found on the
  way: some bytes have no token, and find drops them as HF does (DESIGN.md, *Model and
  weights*).
- [x] **Coder:** a port of `coder.js`'s algorithm with `num-bigint`, tested without the model,
  against `coder.js` on synthetic frequency tables (ENGINE.md, *Coder*).
  - [x] **Reviewed:** the coder must be consistent with itself, not with the POC; it keeps the
    POC's algorithm since nothing in it needs changing (DESIGN.md, *Coder*).
- [x] **API and native CLI** (ENGINE.md, *API*, *Crates*): one `Model` trait over both paths,
  decoders and encoders that own their state, the document rules in the engine, `likely decode`
  and `likely encode`; tested on the tiny model. The real model's test vectors, which the CLI generates, are left to *Tests* (below).
- [x] **Tiny test model in the repo,** written as a GGUF with `gguf-py` by a script
  (`tools/tiny.py`, 81 KB), with llama.cpp's logits on it. With it, tests for the `likely`
  commands that run a model: `logits`, `ppl`, `bench`, `fingerprint`, `trace`; and the engine's
  forward pass against llama.cpp and a golden fingerprint, natively and in WASM (ENGINE.md,
  *Validation*). `bench` fed token ids up to 1,000 whatever the vocabulary; it now stays in it.
- [ ] **Tests:** everything in ENGINE.md, *Validation*, *Correctness from Phase 2 on*, up to the
  browsers (Phase 3).

## 2.5. Cloudflare skeleton

Not needed by anything before it: phases 0.5–2 run locally, and Phase 3's checks use a local
server. Done here, before the browser phases, so hosting surprises show up before the app depends
on them.

- [ ] A Worker with static assets, an R2 bucket bound to it, a `/w/…` route serving R2 from the same
  origin, COOP/COEP on every response.
- [ ] Deploy a hello-world page, and serve the GGUF already in R2 (uploaded in Phase 2), to check headers,
  range requests, caching, `Content-Length`, and that
  it's served uncompressed.

## 3. WASM and worker

- [ ] `wasm32` build with SIMD128; threads optional, splitting matmuls by output row.
- [ ] **The worker** and its protocol (DESIGN.md, *Engine*), on the `wasm-bindgen` build of the
  engine without the `validation` feature (ENGINE.md, *API*).
- [ ] **Memory** as in DESIGN.md, *Memory*: one KV slot, retrieved text kept, everything allocated
  once at load, the download streamed into it; a device that can't afford it fails on the boot
  screen.
- [ ] **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand: Playwright's WebKit is a useful extra, but it isn't
  Safari.

## 4. Bare app (no CSS)

The whole loop, unstyled: plain HTML elements, browser defaults, no `crt.css`. The point is to
prove the engine, the worker, the hosting and the app logic together before any design work.

- [ ] **App scaffold** (moved here from Phase 0, since nothing needs it earlier): `app/` with
  TypeScript + Vite, `wasm-bindgen` output wired in, one build script (WASM, then the app),
  Vitest and Playwright.
- [ ] Served from Cloudflare (`wrangler dev`, then a real deploy): app from static assets, weights and
  engine `.wasm` from R2 through the Worker, with COOP/COEP.
- [ ] Load: download with progress, Cache API, hash check; a load error shown as text.
- [ ] Open an address, a random document, find a text and open its address; Prev / Next / Stop;
  end-of-text, and the token limit; self-test with fingerprints.
- [ ] Pages and URL as in DESIGN.md, *Pages and navigation*: no page in the URL,
  back/forward, keyboard keys, cuts on characters. Prefetch waits for Phase 5. The URL carries a
  development edition tag (`e=dev`); Phase 6 makes it `v1`.
- [ ] **How many KV slots the app holds:** one decoder, and an encoder only for a find, or both
  at once, over the memory budget (DESIGN.md, *Memory*).
- [ ] Per-token bits available to the page (a plain number or `title` is enough here).
- [ ] **App logic separate from the DOM:** a state machine (states as in design/UI.md) plus a thin
  view. Phase 5 swaps the view; the logic, tested with Vitest, stays.

**Done when:** on the deployed site, in Chrome, Firefox and Safari, a shared link opens the same document with the same self-test fingerprint, and find → open
round-trips.

## 5. App: design

Build on `design/crt.css` and `design/crt-layout.js` (ported to TS); match
`design/reference.html`. A new view over the bare app's state machine.

- [ ] Boot screen with the real download meter.
- [ ] States `home`, `loading`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `selftest`, `error`, with surprisal shading from real per-token bits (tune the 14-bit ceiling
  here).
- [ ] Layout modes (desktop, stacked, mobile), touch bar.
- [ ] **Prefetch the next page in the background,** one page ahead only, while the reader reads the
  current one.
- [ ] Error state inside the normal UI (a decode failing after load): needs a small design pass.
- [ ] Unsupported-edition warning: needs a small design pass (likely the status line or a line above
  the page).

## 6. Edition freeze (`v1`)

- [ ] Lock the `v1` edition record (DESIGN.md, *Determinism and editions*), with the 4,096 cap.
  The app shows the edition.
- [ ] Upload the edition's weights and engine `.wasm` to R2 under immutable, hash-named keys
  (`v1/…`).
- [ ] The URL's edition goes from `dev` to `v1`, and the unsupported-edition fallback and warning go
  in.
- [ ] Publish the test vectors and the native CLI, so anyone can check an address offline.

## 7. App: the rest

The "not designed yet" list in design/UI.md, each a short design round then build:

- [ ] Bands: live bits-per-token instrument, document stats, the address on paper tape, about text.
- [ ] Settings screen (phosphor, font, effects) and where self-test lives.
- [ ] Swipe to turn pages on phones; focus order and screen-reader labels.
- [ ] Bundle the fonts (no Google Fonts at runtime).

## 8. Launch

- [ ] Custom domain on the Cloudflare Worker (name: *The Likely Library* for now, may change).
- [ ] A service worker for offline use after the first visit.
- [ ] A short about/how-it-works page.
- [ ] Check Rocket Loader and similar optimisations are off.
- [ ] Check the notices are complete: `THIRD_PARTY_NOTICES` matches what actually ships (regenerate
  the crate list, fonts, ggml if ported), the model license sits next to the weights in R2, and
  the about band credits the model.
- [ ] Then: share addresses.

## 9. Deep links (maybe; very low priority)

Rejected for `v1` (DESIGN.md, *Pages and navigation*): a deep page means decoding every page
before it first. Possibly added after launch if that wait can be made bearable.

- [ ] `&p=<page>` in the URL, within the 4,096-token cap; opening one decodes up to page p behind
  a loading bar (pages done, time left), cancellable, and if the document ends earlier it shows
  the last page. Needs a design pass for the loading screen.

## 10. Rolling context (after launch)

Documents that reach the 4,096 cap continue instead of stopping, and find takes texts of any
length. Moved here from Phase 1b, since it keeps `v1`'s pages: the design, and what changes at the
cap, in DESIGN.md, *Rolling context*.

- [ ] Build the rolling KV cache with an attention sink, and the sink re-rotation with our own
  `sin`/`cos`. The engine's numerics up to the cap stay exactly `v1`'s.
- [ ] **Measure:** perplexity on long texts at W = 4,096 vs full context (texts up to 8,192 tokens,
  the trained context), and ms/token at steady state (for information, not a gate).
- [ ] **Check compatibility:** `v1`'s test vectors and fingerprints still pass, and a document's
  first 4,096 tokens match `v1`'s.
- [ ] **Edition:** W and the sink rule join it. **Decide first:** rolling context inside `v1`, or
  a new edition that declares `v1` compatible (no warning, URL kept), and add that case to
  DESIGN.md, *Determinism and editions*.
- [ ] **App:** the `limit` state goes; page labels without a total; tests past W on the tiny test model; `reference.html` and
  UI.md updated.

## Open questions

**Later, once everything else is done:**

- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?
