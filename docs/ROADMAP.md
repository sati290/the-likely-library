# The Likely Library: implementation roadmap

From the POC to the real app. The POC settled what the library _is_ (the mapping, determinism rules,
paging) and how it _looks_ (`design/`). What's left is a new engine, the app on top of it, and a
first edition that never changes once published.

This file is the plan: phases, tasks, gates and open questions. How things work and why is in
[DESIGN.md](DESIGN.md); the engine's internals in [ENGINE.md](ENGINE.md); the screen and every
state in [design/UI.md](design/UI.md).

## The rules that shape the plan

**An edition is frozen the moment its first address is shared** (what defines one: DESIGN.md,
_Determinism and editions_). So the plan front-loads everything that touches numerics, proves it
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

| #   | Phase                  | Ends with                                                            | Gate                        |     |
| --- | ---------------------- | -------------------------------------------------------------------- | --------------------------- | --- |
| 0   | Decisions and setup    | Licenses, engine workspace, weights source                           | —                           | ✅  |
| 0.5 | Model and quantization | Model + GGUF chosen with llama.cpp's tools: 135M Q8_0, context 4,096 | **Choice made**             | ✅  |
| 1   | Engine spike           | Go / no-go on our own Rust engine: **go**                            | **Go/no-go**                | ✅  |
| 2   | Engine core            | Native CLI that decodes and encodes, test vectors                    | Tests green natively        |     |
| 2.5 | Cloudflare skeleton    | Worker + R2 serving the 145 MB GGUF with the right headers           | —                           |     |
| 3   | WASM and worker        | Engine in a Web Worker, bit-identical to native                      | **Cross-browser identical** |     |
| 4   | Bare app               | Full loop in an unstyled page, deployed to Cloudflare                | **Full loop works**         |     |
| 5   | App: design            | The `design/` states on top of the bare app                          | —                           |     |
| 6   | Edition freeze         | `v1` constants fixed, weights and engine in R2, vectors published    | **Freeze**                  |     |
| 7   | App: the rest          | Bands, settings, self-test entry, a11y, swipe                        | —                           |     |
| 8   | Launch                 | Public site                                                          | —                           |     |
| 9   | Deep links (maybe)     | `&p=` links with a loading bar; very low priority                    | —                           |     |
| 10  | Rolling context        | Documents past 4,096 tokens, every `v1` address unchanged            | —                           |     |

## 0. Decisions and setup ✅

- [x] **License files**: `LICENSE-MIT` and `LICENSE-APACHE` at the root (dual MIT OR
      Apache-2.0, the Rust convention). `THIRD_PARTY_NOTICES` credits SmolLM2 (Apache-2.0), ggml
      (MIT, needed if engine code is ported from it), the fonts (OFL 1.1, bundled unmodified; check
      the Reserved Font Name before subsetting) and the crates (generated with `cargo about` once
      there are any). No GPL dependencies; check the GGUF loader crate's license when picking it.
- [x] **Repo layout** (DESIGN.md, _Stack and hosting_): `poc/`, `docs/` and `engine/` done. `app/`
      waits for Phase 4: the first phases are engine-only.
- [x] **Engine toolchain**: a Cargo workspace in `engine/` with one crate, `likely-engine`
      (`no_std`); Rust pinned in `engine/rust-toolchain.toml` with the `wasm32-unknown-unknown`
      target. `wasm-bindgen` joins in Phase 3.
- [x] **Weights source** (DESIGN.md, _Model and weights_): all the candidates (135M and
      360M, Q8_0, Q5_0 and Q4_0) made by us from HuggingFaceTB's base safetensors at pinned commits, with
      llama.cpp `v1.1.1`: f32 GGUF, then `llama-quantize` with the tied embedding pinned to Q8_0.
      Rebuilds give the same SHA-256. The published GGUFs (checked 2026-12) were rejected as sources:

  | Repo                                    | Files                       | Notes                                                              |
  | --------------------------------------- | --------------------------- | ------------------------------------------------------------------ |
  | `ggml-org/SmolLM2-135M-GGUF`            | BF16, Q8_0 (145 MB), Q4_K_M | The llama.cpp project's own. **135M only.** Kept as a cross-check. |
  | `QuantFactory/SmolLM2-{135M,360M}-GGUF` | Q2_K…Q8_0, incl. Q4_0       | Third party (2024), sloppy metadata                                |
  | `mradermacher/SmolLM2-{135M,360M}-GGUF` | Q8_0, K-quants, f16         | Third party (2025), no Q4_0                                        |

- [x] **Edition record and fetch script**: `editions/dev.toml` and `tools/weights.py`
      (`tools/README.md`): `build [--edition E] [NAME…]` lazily sets up llama.cpp, the locked tools
      venv (`tools/uv.lock`) and llama.cpp's tools, fetches the sources and builds the GGUFs, into the git-ignored `.cache/`. Until Phase 2.5 the sources come from Hugging Face; from 2.5 on, the GGUF also lives
      in public R2 and the source safetensors in a private R2 archive.

## 0.5. Model and quantization choice (llama.cpp's tools) ✅

Decide the model and GGUF _before_ the engine, so the engine implements only the ggml types that
GGUF uses (plus an f32 reference path, native only). Each edition is pinned to its own engine
build, which implements only its own edition's ggml types (a Q5_0 or Q4_0 edition still needs
Q8_0 for the embedding and the activations).

- [x] **How: llama.cpp's own tools on the candidate GGUFs**, no simulation of our own. Our engine
      adopts ggml's whole quantization scheme (weights, activations, KV), so llama.cpp measures what
      the engine will do, up to float summation order.
- [x] **Measurements** (`tools/measure.py`, results and reading in
      [MODEL-CHOICE.md](MODEL-CHOICE.md)):
  - **Bits per token on a varied text corpus** (wiki, fiction, code): `llama-perplexity` at
    context 4,096, bits/token = log₂(perplexity). Not just a quality proxy: it _is_ the library's
    measure, the average address length per token. Again at context 512, for first pages, and
    for 135M Q8_0 from 1,024 to the trained 8,192 (360M Q5_0 at 2,048).
  - **KV cache:** Q8_0 vs f16, both with flash attention: Q8_0 costs at most +0.002 bits/token.
  - **Random samples at temperature 1** from token 0, read by eye, and whole random documents to
    the cap (sampled through llama.cpp's C API: `llama-completion` can't start at token 0).
  - Peak memory: GGUF size + one KV slot at 4,096.
  - **K-quants** checked and dropped: Q4_K_M ends up mostly Q5_0 (DESIGN.md, _Model and
    weights_).
- [x] **Candidates:** 135M and 360M, each Q8_0, Q5_0 and Q4_0 (Q5_0 added once Q4_0 measured that
      costly), our own files (`editions/dev.toml`), the tied embedding Q8_0 in all of them. Peak is
      before scratch buffers (DESIGN.md, _Memory_):

  | Model / weights | Bits/token | Weights |    KV |    Peak |
  | --------------- | ---------: | ------: | ----: | ------: |
  | 135M Q8_0       |      3.216 |  145 MB | 50 MB | ~195 MB |
  | 135M Q5_0       |      3.290 |  105 MB | 50 MB | ~155 MB |
  | 135M Q4_0       |      3.543 |   92 MB | 50 MB | ~142 MB |
  | 360M Q8_0       |      2.887 |  386 MB | 89 MB | ~476 MB |
  | 360M Q5_0       |      2.934 |  268 MB | 89 MB | ~358 MB |
  | 360M Q4_0       |      3.079 |  229 MB | 89 MB | ~318 MB |

- [x] **Pick** (2026-12-05): **135M Q8_0 at context 4,096**, chosen for size (145 MB download,
      ~195 MB peak) over 360M's 10% fewer bits per token. Memory budget set at **200 MB peak**,
      scratch included (DESIGN.md, _Memory_). The reasons and the rejected options are in
      DESIGN.md, _Model and weights_. `editions/dev.toml` still lists every candidate, so the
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
       `-Zbuild-std` threads work, ENGINE.md, _WASM build_), against the POC baseline (DESIGN.md,
       _Baseline measurements_).
9. [x] **Decide** go/no-go: results and the decision in [ENGINE-SPIKE.md](ENGINE-SPIKE.md), and the
       spike's open choices (`exp` precision, RoPE angles, block order, WASM threads) settled.

**Go** when ENGINE-SPIKE.md's six criteria hold. **No-go** falls back to llama.cpp/ggml in
WASM (DESIGN.md, _Engine_). **Decided: go** (2026-12-05; ENGINE-SPIKE.md). Left over: the
Firefox fingerprint (criterion 4), at the latest with Phase 3's cross-browser CI.

## 2. Engine core

Builds on Phase 1's crates (ENGINE.md), following DESIGN.md (_Coder_, _Determinism and editions_,
_Model and weights_, _Engine_).

- [x] **Clean up the spike's code first,** before building on it: `trace` kept as a validation
      tool behind `Engine::step_traced`, `LIKELY_VERBOSE` and `Engine::allocated` gone, the FFN's own
      buffer, the f32 reference path's scratch allocated once, a `Forward` trait for both paths
      instead of the CLI's `Model` enum, `.npy` reference files instead of ad hoc formats; tests for
      what the spike only checked by hand (SIMD vs scalar kernels under wasmtime, the `likely`
      commands that need no model); `dexp` pinned by golden values from `coder.js`; crates where
      they're as good (`lexopt`; `half` and `npyz` checked and declined, with the rest: ENGINE.md,
      _Our own code, and why_); CI
      for build, lints and tests (`.github/workflows/engine.yml`).
- [ ] **Drift check in CI** (a job added to `.github/workflows/engine.yml`): the logit fingerprint over
      256 steps natively (1 and 4 threads) and in Deno (scalar and SIMD128 builds), against a golden
      value in the repo; an intended change updates it in the same commit. The weights are
      ggml-org's pinned Q8_0 GGUF (`editions/dev.toml`), downloaded once and cached: its tensors are
      byte-identical to ours and its fingerprint the same. A few minutes per run, mostly building.
      Optional: a 4,096-step run weekly or by hand, and a macOS ARM runner. The tiny test model
      (below) adds a no-download check later; the llama.cpp comparisons (ENGINE.md, _Validation_)
      stay local.
- [ ] **Prettier over the whole repo** (deferred): JS, HTML, CSS, JSON, YAML and Markdown, run on
      Node (installed through fnm), Markdown with `proseWrap: preserve`; the first run as one
      formatting-only commit, listed in `.git-blame-ignore-revs`; a check in CI. Pinned in a
      root `package.json` (private, Prettier as an exact-version dev dependency, with
      `package-lock.json`) and the Node version in `.node-version`, which fnm reads: Prettier formats
      the whole repo, so it belongs at the root, and needn't wait for Phase 4. `app/` joins later as
      an npm workspace of that root, sharing the one lockfile.
- [ ] **Numerics:** the coder's f64 `exp` (port of `coder.js`'s `dexp`) next to Phase 1's kernels;
      fixed reduction order, no FMA or relaxed SIMD, no per-CPU code paths.
- [x] **GGUF loader:** Phase 1's own parser is kept; the crates checked need `std`, copy, or
      bring heavy dependencies (ENGINE.md, _Our own code, and why_).
- [ ] **Batched prefill** for find, safe by construction (DESIGN.md, _Determinism and editions_):
      matrix multiplies reuse each weight row across the batch, each dot product still `dot_row`'s
      (SIMD included). **Test:** batched logits equal one-token steps bit for bit, at batch sizes 1,
      2, odd and full, and across a batch boundary. **Measure:** ms/token against batch size, to pick
      the batch size within the scratch budget (DESIGN.md, _Memory_).
- [ ] **Streaming load:** the GGUF streamed into pre-allocated memory, hashed with a streaming
      SHA-256 on the way.
- [ ] **Tokenizer** from the GGUF metadata. Its vectors need the real GGUF's metadata: the tiny
      test model can't carry the 49k vocabulary.
- [ ] **Coder:** a port of `coder.js`'s algorithm with `num-bigint`, tested without the model,
      against `coder.js` on synthetic frequency tables (ENGINE.md, _Coder_).
  - [x] **Reviewed:** the coder must be consistent with itself, not with the POC; it keeps the
        POC's algorithm since nothing in it needs changing (DESIGN.md, _Coder_).
- [ ] **API and native CLI** (its commands: ENGINE.md, _Crates_); the CLI generates the test
      vectors.
- [ ] **Tiny test model in the repo,** written as a GGUF with `gguf-py` by a script. With it, tests for the `likely` commands that run a
      model: `logits`, `ppl`, `bench`, `fingerprint`, `trace`.
- [ ] **Tests:** everything in ENGINE.md, _Validation_, _Correctness from Phase 2 on_, up to the
      browsers (Phase 3).

## 2.5. Cloudflare skeleton

Not needed by anything before it: phases 0.5–2 run locally, and Phase 3's checks use a local
server. Done here, before the browser phases, so hosting surprises show up before the app depends
on them.

- [ ] A Worker with static assets, an R2 bucket bound to it, a `/w/…` route serving R2 from the same
      origin, COOP/COEP on every response.
- [ ] Deploy a hello-world page and the GGUF chosen in 0.5 (135M Q8_0, 145 MB) to check headers,
      range requests, caching, `Content-Length`, and that
      it's served uncompressed.
- [ ] Upload the chosen GGUF to public R2 and the source safetensors to the private archive; the fetch
      script switches to R2.

## 3. WASM and worker

- [ ] `wasm32` build with SIMD128; threads optional, splitting matmuls by output row.
- [ ] **The worker** and its protocol (DESIGN.md, _Engine_).
- [ ] **Memory** as in DESIGN.md, _Memory_: one KV slot, retrieved text kept, everything allocated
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
- [ ] Pages and URL as in DESIGN.md, _Pages and navigation_: no page in the URL,
      back/forward, keyboard keys, cuts on characters. Prefetch waits for Phase 5. The URL carries a
      development edition tag (`e=dev`); Phase 6 makes it `v1`.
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

- [ ] Lock the `v1` edition record (DESIGN.md, _Determinism and editions_), with the 4,096 cap.
      The app shows the edition.
- [ ] Upload the edition's weights and engine `.wasm` to R2 under immutable, hash-named keys
      (`editions/v1/…`).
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

- [ ] Custom domain on the Cloudflare Worker (name: _The Likely Library_ for now, may change).
- [ ] A service worker for offline use after the first visit.
- [ ] A short about/how-it-works page.
- [ ] Check Rocket Loader and similar optimisations are off.
- [ ] Check the notices are complete: `THIRD_PARTY_NOTICES` matches what actually ships (regenerate
      the crate list, fonts, ggml if ported), the model license sits next to the weights in R2, and
      the about band credits the model.
- [ ] Then: share addresses.

## 9. Deep links (maybe; very low priority)

Rejected for `v1` (DESIGN.md, _Pages and navigation_): a deep page means decoding every page
before it first. Possibly added after launch if that wait can be made bearable.

- [ ] `&p=<page>` in the URL, within the 4,096-token cap; opening one decodes up to page p behind
      a loading bar (pages done, time left), cancellable, and if the document ends earlier it shows
      the last page. Needs a design pass for the loading screen.

## 10. Rolling context (after launch)

Documents that reach the 4,096 cap continue instead of stopping, and find takes texts of any
length. Moved here from Phase 1b, since it keeps `v1`'s pages: the design, and what changes at the
cap, in DESIGN.md, _Rolling context_.

- [ ] Build the rolling KV cache with an attention sink, and the sink re-rotation with our own
      `sin`/`cos`. The engine's numerics up to the cap stay exactly `v1`'s.
- [ ] **Measure:** perplexity on long texts at W = 4,096 vs full context (texts up to 8,192 tokens,
      the trained context), and ms/token at steady state (for information, not a gate).
- [ ] **Check compatibility:** `v1`'s test vectors and fingerprints still pass, and a document's
      first 4,096 tokens match `v1`'s.
- [ ] **Edition:** W and the sink rule join it. **Decide first:** rolling context inside `v1`, or
      a new edition that declares `v1` compatible (no warning, URL kept), and add that case to
      DESIGN.md, _Determinism and editions_.
- [ ] **App:** the `limit` state goes; page labels without a total; tests past W on the tiny test model; `reference.html` and
      UI.md updated.

## Open questions

**Later, once everything else is done:**

- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?
