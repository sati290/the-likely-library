# The Likely Library: implementation roadmap

From the POC to the real app. The POC settled what the library *is* (the mapping, determinism rules,
paging) and how it *looks* (`design/`). What's left is a new engine, the app on top of it, and a
first edition that never changes once published.

Background: [DESIGN.md](DESIGN.md) (mapping, determinism, why a new engine, stack and hosting) and
[design/UI.md](design/UI.md) (the screen and every state).

## The rules that shape the plan

**An edition is frozen the moment its first address is shared.** Model weights, quantization,
every kernel's operation order, `exp`, the tokenizer, the coder constants and the token cap all
define it. So the plan front-loads everything that touches numerics, proves it bit-identical across
platforms, and only then builds UI on top. UI work can change forever; engine work after the freeze
means a new edition.

**Prefer standards** (file formats, conventions, tools) throughout the pipeline, unless they
carry a significant runtime performance or implementation cost. Example: weights as GGUF with
standard ggml types, rather than a format of our own.

**A toy first and foremost.** No long-term promises: old editions may be kept available, but
nothing guarantees it, and until `v1` no address is stable (POC and development addresses can break at any
time).

**The full loop works before any design.** An unstyled app (plain HTML, no CSS) runs the real
engine, from the real hosting, end to end, before the CRT look is touched.

## Phases at a glance

| # | Phase | Ends with | Gate |
|---|---|---|---|
| 0 | Decisions and setup | Repo layout, toolchain, Cloudflare skeleton | — |
| 0.5 | Model and quantization | Model + GGUF chosen with llama.cpp's tools | **Choice made** |
| 1 | Engine spike | Go / no-go on our own Rust engine | **Go/no-go** |
| 2 | Engine core | Native CLI that decodes and encodes, test vectors | Tests green natively |
| 3 | WASM and worker | Engine in a Web Worker, bit-identical to native | **Cross-browser identical** |
| 4 | Bare app | Full loop in an unstyled page, deployed to Cloudflare | **Full loop works** |
| 5 | App: design | The `design/` states on top of the bare app | — |
| 6 | Edition freeze | `v1` constants fixed, weights and engine in R2, vectors published | **Freeze** |
| 7 | App: the rest | Bands, settings, self-test entry, a11y, swipe | — |
| 8 | Launch | Public site | — |

## 0. Decisions and setup

- **Public repo, dual-licensed MIT OR Apache-2.0** (the Rust convention): `LICENSE-MIT` and
  `LICENSE-APACHE` at the root. A `THIRD_PARTY_NOTICES` file credits SmolLM2 (Apache-2.0), ggml
  (MIT, needed if engine code is ported from it), the fonts (OFL 1.1, bundled unmodified; check
  the Reserved Font Name before subsetting) and the crates (generated with `cargo about`). The
  model's license is served next to the weights in R2, and the about band credits the model. No
  GPL dependencies; check the GGUF loader crate's license when picking it.
- **Repo.** Keep this repo: a Cargo workspace in `engine/`, the front end in `app/` with a root
  `package.json`, the POC moved to `poc/` so it still runs as a reference, the notes in `docs/`.
- **Toolchain.** TypeScript + Vite, no UI framework; Rust → WASM via `wasm-bindgen`; one script
  builds the WASM, then the app. Vitest and Playwright. (Why: DESIGN.md, *stack and hosting*.)
- **Cloudflare skeleton.** A Worker with static assets, an R2 bucket bound to it, a `/w/…` route
  serving R2 from the same origin, COOP/COEP on every response. Deploy a hello-world page and a
  dummy 140 MB file early, to check headers, range requests, caching and `Content-Length`.
- **Weights source: a standard GGUF, not our own requantization.** Either a published one,
  pinned to its Hugging Face repo commit, or one made once with llama.cpp's own converter and
  quantizer at a pinned version, with the commands recorded. Not from the POC's ONNX export.
  The GGUF's hash defines the edition; the llama.cpp version only matters for rebuilding it.
  No custom `requant` tool. Available for the **base** models (checked 2026-12):

  | Repo | Files | Notes |
  |---|---|---|
  | `ggml-org/SmolLM2-135M-GGUF` | BF16, Q8_0 (145 MB), Q4_K_M | The llama.cpp project's own. **135M only.** All matrices Q8_0, norms F32. |
  | `QuantFactory/SmolLM2-{135M,360M}-GGUF` | Q2_K…Q8_0, incl. Q4_0 | Third party (2024), sloppy metadata |
  | `mradermacher/SmolLM2-{135M,360M}-GGUF` | Q8_0, K-quants, f16 | Third party (2025), no Q4_0 |

  HuggingFaceTB publishes GGUFs only for the Instruct models (not wanted). For 360M, prefer
  making our own with llama.cpp over a third-party file.
- **Weights are not in git.** Too big (90–400 MB per edition; GitHub rejects files > 100 MB, LFS
  quotas are small). The repo holds the edition record: GGUF source (repo + commit, or
  llama.cpp version + commands), SHA-256 of the GGUF. Public R2 holds the canonical GGUF; a
  private R2 archive keeps the source safetensors (and the third-party file, if one is used).
  Locally, a script fetches from R2 into a git-ignored cache and checks the hash.

## 0.5. Model and quantization choice (llama.cpp's tools)

Decide the model and GGUF *before* the engine, so the engine implements only the ggml types that
GGUF uses (plus an f32 reference path, native only). No need for several formats in one engine
build: each edition is pinned to its own engine build in R2, so old formats live in old builds.

- **How: llama.cpp's own tools on the candidate GGUFs**, no simulation of our own. Our engine
  adopts ggml's whole quantization scheme (weights, activations, KV), so llama.cpp measures what
  the engine will do, up to float summation order.
- **Measure:**
  - **Bits per token on a varied text corpus:** `llama-perplexity`, bits/token = log₂(perplexity).
    Not just a quality proxy: it *is* the library's measure, the average address length per token.
  - **KV cache:** the same with `-ctk q8_0 -ctv q8_0` vs f16, to confirm int8 KV holds up.
  - **Random samples at temperature 1,** read by eye (llama.cpp sampling): what readers see on
    random pages.
  - Peak memory: GGUF size + one KV slot at 4,096.
- **Candidates** (Q8_0 KV, context 4,096; Q8_0 = int8 and Q4_0 = int4, both blocks of 32 with an
  fp16 scale). Sizes are the real published files:

  | Model / weights | Weights | KV | Peak |
  |---|---|---|---|
  | 135M Q8_0 | 145 MB | 47 MB | ~195 MB |
  | 135M Q4_0 | 92 MB | 47 MB | ~140 MB |
  | 360M Q8_0 | 386 MB | 84 MB | ~470 MB |
  | 360M Q4_0 | 229 MB | 84 MB | ~315 MB |

  In the Q4_0 files the token embedding stays Q8_0: SmolLM2 ties it to the output layer, and
  llama.cpp keeps that tensor at higher precision. The engine needs Q8_0 kernels in any case.
  K-quants (Q4_K_M etc.) are better at the same size but cost more kernel work: consider them
  only if Q4_0 loses too much.
- **Pick** the lowest bits per token that fits the memory budget (to confirm on the oldest phone
  we support). 360M Q4_0 is the interesting one: a better model at ~315 MB. If 135M Q8_0 wins,
  the ggml-org file is used as is.
- **Speed** needs the real engine; it's measured in the spike, as information.
- GGUF tensor types name the format, so a later edition can use another ggml type without
  restructuring.

## 1. Engine spike (go/no-go)

As planned in DESIGN.md, kept small and throwaway-friendly:

1. `runq.c`-style forward pass for SmolLM2 in Rust: RMSNorm, RoPE, GQA, SwiGLU; weights in the
   GGUF chosen in 0.5; KV cache that lives in WASM memory and is appended in place.
   Confirms the choice (bits per token close to `llama-perplexity`'s) rather than making it.
2. Logits close to the f32 reference (top-k agreement, KL on a few hundred tokens), and close to
   **llama.cpp running the same GGUF** (an independent implementation on identical weights);
   native vs WASM in Chrome and Firefox **bit-identical**.
3. ms/token at context 16 / 1,024 / 4,096, 1 and 4 threads, against the POC table.

**Go** if WASM 1-thread stays roughly flat with depth (target: ≤ 30 ms/token at 4,096, vs ~70+ now)
and bits match. **No-go** falls back to llama.cpp/ggml in WASM (DESIGN.md, second choice).

### 1b. Optional: rolling context (may be skipped)

Lifts the link between context length and document length: keep decoding past the window with a
fixed-size context. Deterministic as long as the window size and eviction rule are part of the
edition. If skipped, the 4,096-token cap stays as it is.

- **Approach: rolling KV cache with attention sinks** (StreamingLLM style). Keep the first token
  (token 0 at position 0, a natural sink) plus the last W tokens; evict the oldest entry each step,
  no recomputation. Cost per token stays at the cost at context W: flat speed, fixed memory.
  Documents shorter than W are unchanged.
- **Rejected alternatives:** re-reading the last W tokens every step (W model steps per token);
  sliding in jumps (re-read W tokens every C − W tokens; needs deterministic batched prefill,
  quality dips after each jump).
- **RoPE positions:** window keys keep their absolute positions (rotated once, only distances
  matter). Sink keys are stored unrotated and rotated each step as if just before the window, so
  their distance never exceeds W. Positions grow without bound, so our own deterministic
  `sin`/`cos` (f64, fixed range reduction) instead of a table.
- **Window: W = 4,096** (decided on memory, not speed: see Phase 3's memory budget). Deep pages
  are allowed to be slow; the reader decides whether to keep pressing NEXT.
- **Measure:** perplexity on long texts at W = 4,096 vs full context, and ms/token at steady state
  (for information, not a gate).
- **If implemented, documents run on: no token cap.** The practical limit is the reader not
  pressing NEXT forever. Pages show `PAGE 12` instead of `12/16`; the `limit` state goes away.
  Find uses the same window rule, so texts of any length can be found. W and the number of sinks
  join the edition.
- **If implemented, nothing may jump straight to a deep page.** Page p means decoding every page
  before it (page 1,000 ≈ 1¾ hours), so:
  - The URL holds the address only, no page (`#a=<address>`, no `&p=`). Shared links open page 1.
  - Back/forward and PREV/NEXT move one page at a time within what has already been retrieved.
  - Reload, or returning to an evicted document, opens it at page 1.
  - No "go to page" control, anywhere.
  - Phases 4–5 follow this instead of the `&p=` deep links, and `reference.html`/UI.md get
    updated.

## 2. Engine core

One crate, `no_std`-friendly numerics, no libm on the coding path.

- **Numerics module:** our own `exp` (port of `coder.js`'s `dexp`), softmax, RMSNorm, fixed
  reduction order everywhere. No FMA contraction, no relaxed SIMD, no per-CPU code paths.
- **Weights file: GGUF with standard ggml types** (Q8_0 / Q4_0, per 0.5). Standards through the
  whole pipeline: llama.cpp can run our exact weights as a cross-check, the fallback engine
  loads the same file, standard tools (`gguf-dump`, the HF viewer) can inspect it, and the
  tokenizer lives in the same file. The engine reads llama.cpp's conventions: tensor names
  (`blk.0.attn_q.weight`, …), metadata keys, and Q/K weights already permuted by its HF converter
  for RoPE (an easy trap: apply RoPE the way llama.cpp does for these files).
- **Loader:** a light GGUF crate (e.g. `ggus`, `gguf-rs`; check maturity), else our own parser
  (~250 lines). Parsing doesn't touch the numerics, so a library costs no determinism. Not
  candle just for this (it pulls in all of `candle-core`). Unaligned Q8_0 blocks (34 bytes) are
  fine: WASM `v128.load` needs no alignment.
- **Activation quantization: ggml's scheme.** As ggml does on CPU for Q8_0 and Q4_0 weights,
  activations are quantized to Q8_0 blocks of 32 before each matrix multiply. It's per-row,
  within one token, so a batched prefill is identical to one-token-at-a-time steps (the POC's
  dynamic quantization was per-batch, which forced one token per call). Verify it; if true,
  **find gets batched and much faster**. KV cache: Q8_0 as well (per 0.5).
- **Tokenizer:** byte-level BPE + the pre-tokenizer regex, vocab 49,152, with vocab and merges
  read from the GGUF metadata (one file, one hash for weights *and* tokenizer); test vectors
  against HF `tokenizers` (Unicode, CJK, emoji, code, whitespace runs).
- **Coder:** port the BigInt arithmetic coder exactly (2²⁴ totals, freq ≥ 1, shift at 2⁴⁰ by 32,
  last symbol absorbs remainder). Tested **without the model** by feeding synthetic frequency
  tables and comparing against `coder.js`: the coder spec carries over unchanged.
- **API:** `Document { open(address), step() -> (token, bits), page(n) }`, `encode(text) ->
  address`, fingerprint of every frequency table.
- **Native CLI:** `decode <addr>`, `encode <text>`, `fingerprint`, `bench`. Generates the test
  vectors.
- **Tests:** round-trip (empty, Unicode, gibberish, cap-length), coder vectors, tokenizer vectors,
  golden decode fingerprints at 256 / 1,024 / 4,096 tokens.
- **Tiny test model in the repo:** same architecture, random weights from a fixed seed (2 layers,
  small vocab, a few KB), written as a GGUF with `gguf-py` by a script. Kernel, KV-cache, rolling-window and coder tests run on it in
  milliseconds with no download; only golden fingerprints need the real weights (cached in CI).

## 3. WASM and worker

- `wasm32` build with SIMD128 (fixed semantics); threads optional, splitting matmuls by output row
  so results don't depend on thread count.
- **Runs in a Web Worker.** The UI thread never blocks, so the POC's per-token yield trick goes
  away. Protocol: `load` (progress), `open(addr)`, `next` (streams `{token text, bits}`), `stop`,
  `find(text)`, `selftest`. Old editions' engines are served for as long as the app still
  supports their protocol; no promise beyond that.
- **Memory budget: decided by peak memory, not speed.** Context 4,096 (cap or rolling window),
  Q8_0 KV cache ≈ 11.5 KB/token → 47 MB (POC: ~190 MB). Weights 145 MB. **Peak ≈ 195 MB.**
  (Figures for 135M Q8_0; the model and GGUF chosen in 0.5 set the real ones.)
  - **One KV slot: only the current document keeps decoder state.** Opening another document
    reuses it. Caching previous documents' state (the POC kept 4) would cost 47 MB each for
    little gain.
  - Retrieved pages' *text* is kept for documents visited this session (tiny). Going back shows
    them instantly; NEXT past them decodes that document again from the start.
  - **Allocated once at load:** weights plus the one KV slot. WASM memory never shrinks, so a
    fixed pool makes peak memory independent of what the reader does, and a device that can't
    afford it fails on the boot screen, not mid-document.
  - int8 KV quality is checked in 0.5; fp16 would double the KV (and is slow in WASM).
- **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand until automated (WebKit via Playwright).

## 4. Bare app (no CSS)

The whole loop, unstyled: plain HTML elements, browser defaults, no `crt.css`. The point is to
prove the engine, the worker, the hosting and the app logic together before any design work.

- Served from Cloudflare (`wrangler dev`, then a real deploy): app from static assets, weights and
  engine `.wasm` from R2 through the Worker, with COOP/COEP.
- Load: download with progress, Cache API, hash check; a load error shown as text.
- Open an address, a random document, find a text and open its address; Prev / Next / Stop;
  end-of-text and token limit; self-test with fingerprints.
- URL `#a=<address>&p=<page>`, deep links, back/forward, keyboard keys.
- Paging on characters of the full text (no split emoji/CJK), as in the POC.
- Per-token bits available to the page (a plain number or `title` is enough here).
- **App logic separate from the DOM:** a state machine (states as in design/UI.md) plus a thin
  view. Phase 5 swaps the view; the logic, tested with Vitest, stays.

**Done when:** on the deployed site, in Chrome, Firefox and Safari, a shared deep link opens the
same page with the same self-test fingerprint, and find → open round-trips.

## 5. App: design

Build on `design/crt.css` and `design/crt-layout.js` (ported to TS); match
`design/reference.html`. A new view over the bare app's state machine.

- Boot screen with the real download meter.
- States `home`, `loading`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `selftest`, `error`, with surprisal shading from real per-token bits (tune the 14-bit ceiling
  here).
- Layout modes (wide, stacked, mobile), touch bar.
- **Prefetch the next page in the background** while the reader reads the current one.
- Error state inside the normal UI (a decode failing after load): needs a small design pass.
- Unsupported-edition warning (Phase 6): the page in the current edition plus a warning; needs a
  small design pass (likely the status line or a line above the page).

## 6. Edition freeze (`v1`)

- Lock: model + revision, GGUF hash (weights and tokenizer), engine commit, token cap (keep 4,096 unless the spike
  says otherwise), page size, coder constants. One `EDITION` record; the app shows it.
- Upload the edition's weights and engine `.wasm` to R2 under immutable, hash-named keys
  (`editions/v1/…`). App deploys never touch them.
- **Edition in the URL** (`#e=v1&a=…`). If that edition is still supported, the app serves it
  (its own engine and weights from R2). **If not, it opens the address in the current edition
  and shows a warning** that the link came from an older edition, so the page differs from what
  was shared. The URL then names the current edition, so sharing it again is consistent. Old
  editions may be kept, but no promises (see the rules above).
- Publish the test vectors and the native CLI, so anyone can check an address offline.

## 7. App: the rest

The "not designed yet" list in design/UI.md, each a short design round then build:

- Bands: live bits-per-token instrument, document stats, the address on paper tape, about text.
- Settings screen (phosphor, font, effects) and where self-test lives.
- Swipe to turn pages on phones; focus order and screen-reader labels.
- Bundle the fonts (no Google Fonts at runtime).

## 8. Launch

Custom domain on the Cloudflare Worker (name: *The Likely Library* for now, may change), a service worker for offline use after the first visit,
a short about/how-it-works page. Check Rocket Loader and similar optimisations are off. Check the notices are complete:
`THIRD_PARTY_NOTICES` matches what actually ships (regenerate the crate list, fonts, ggml if
ported), the model license sits next to the weights in R2, and the about band credits the model. Then:
share addresses.

## Open questions

- 135M or 360M, Q8_0 or Q4_0, for edition 1? (Phase 0.5.)
- Rolling context (1b): do it? (If done: W = 4,096, no cap, no deep links.)
- Memory budget: what peak is fine on the oldest phone we want to support? (Feeds 0.5.)

**Later, once everything else is done:**

- Content: random pages will sometimes be offensive, and find gives anyone a shareable link
  showing any text "from the library". A note on the about page, a report path, or nothing?
- Privacy: find runs entirely in the browser, so searched text never leaves the device. Keep it
  that way (no server-side find, no logging of addresses) and say so?

## Decided

- **Find returns the standard tokenization's address,** which may not be the shortest (DESIGN.md,
  known limitations). Left as is for v1.
- **Addresses stay base32 after a fixed `0.`.** No Borges-style hall/shelf/volume formatting.
- **Old editions: might be kept, no promises.** The edition is in every link; a supported
  edition is served; an unsupported one opens in the current edition with a warning. No stable addresses before `v1`.
- **Public repo, dual-licensed MIT OR Apache-2.0.**
- **Name:** *The Likely Library*, may still change.
