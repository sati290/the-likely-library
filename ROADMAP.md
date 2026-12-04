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

**The full loop works before any design.** An unstyled app (plain HTML, no CSS) runs the real
engine, from the real hosting, end to end, before the CRT look is touched.

## Phases at a glance

| # | Phase | Ends with | Gate |
|---|---|---|---|
| 0 | Decisions and setup | Repo layout, toolchain, Cloudflare skeleton | — |
| 0.5 | Model and quantization | Model + weight/activation/KV formats chosen (Python, simulated) | **Choice made** |
| 1 | Engine spike | Go / no-go on our own Rust engine | **Go/no-go** |
| 2 | Engine core | Native CLI that decodes and encodes, test vectors | Tests green natively |
| 3 | WASM and worker | Engine in a Web Worker, bit-identical to native | **Cross-browser identical** |
| 4 | Bare app | Full loop in an unstyled page, deployed to Cloudflare | **Full loop works** |
| 5 | App: design | The `design/` states on top of the bare app | — |
| 6 | Edition freeze | `v1` constants fixed, weights and engine in R2, vectors published | **Freeze** |
| 7 | App: the rest | Bands, settings, self-test entry, a11y, swipe | — |
| 8 | Launch | Public site | — |

## 0. Decisions and setup

- **Repo.** Keep this repo: a Cargo workspace in `engine/`, the front end in `app/` with a root
  `package.json`, the POC moved to `poc/` so it still runs as a reference.
- **Toolchain.** TypeScript + Vite, no UI framework; Rust → WASM via `wasm-bindgen`; one script
  builds the WASM, then the app. Vitest and Playwright. (Why: DESIGN.md, *stack and hosting*.)
- **Cloudflare skeleton.** A Worker with static assets, an R2 bucket bound to it, a `/w/…` route
  serving R2 from the same origin, COOP/COEP on every response. Deploy a hello-world page and a
  dummy 140 MB file early, to check headers, range requests, caching and `Content-Length`.
- **Weights source.** Requantize from the original `HuggingFaceTB/SmolLM2-*` safetensors at a
  pinned revision, not from the ONNX export.

## 0.5. Model and quantization choice (Python, simulated)

Decide the model and formats *before* the engine, so the engine implements one quantized format
(plus an f32 reference path, native only). No need for several formats in one engine build: each
edition is pinned to its own engine build in R2, so old formats live in old builds.

- **How:** PyTorch with the HF model; *simulate* each candidate by quantizing and dequantizing
  weights (and activations, and the KV cache) exactly as the engine will (group size, scale type,
  rounding). Not bit-identical to the engine, but quality matches within noise. About a day.
- **Measure:**
  - **Bits per token on a varied text corpus.** Not just a quality proxy: it *is* the library's
    measure, the average address length per token.
  - **Random samples at temperature 1,** read by eye: what readers see on random pages.
  - Peak memory, from the formats (weights + one KV slot at 4,096).
- **Candidates** (int8 KV, context 4,096; weights in groups of 32 with fp16 scales):

  | Model / weights | Weights | KV | Peak |
  |---|---|---|---|
  | 135M int8 | ~145 MB | 47 MB | ~190 MB |
  | 135M int4 | ~80 MB | 47 MB | ~125 MB |
  | 360M int8 | ~385 MB | 84 MB | ~470 MB |
  | 360M int4 | ~205 MB | 84 MB | ~290 MB |

  Also: int8 vs f32 activations; int8 vs f32 KV (confirms int8 KV holds up).
- **Pick** the lowest bits per token that fits the memory budget (to confirm on the oldest phone
  we support). 360M int4 is the interesting one: a better model at ~290 MB.
- **Speed** needs the real engine; it's measured in the spike, as information.
- The weight file header carries a format tag, so a later edition can add a format without
  restructuring.

## 1. Engine spike (go/no-go)

As planned in DESIGN.md, kept small and throwaway-friendly:

1. `runq.c`-style forward pass for SmolLM2 in Rust: RMSNorm, RoPE, GQA, SwiGLU; weights in the
   format chosen in 0.5; KV cache that lives in WASM memory and is appended in place.
   Confirms the choice (bits per token close to the Python simulation) rather than making it.
2. Logits close to the f32 reference (top-k agreement, KL on a few hundred tokens); native vs
   WASM in Chrome and Firefox **bit-identical**.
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
- **Quantization of weights:** our own file format: header (edition, format tag, shapes,
  hashes) + quantized blocks (format from 0.5) + scales. A small `requant` tool produces it from safetensors.
- **Activation quantization:** per-row, within one token, in a fixed order. This makes a batched
  prefill identical to one-token-at-a-time steps (the POC's dynamic quantization was per-batch,
  which forced one token per call). Verify it; if true, **find gets batched and much faster**.
- **Tokenizer:** byte-level BPE + the pre-tokenizer regex, vocab 49,152; test vectors against
  HF `tokenizers` (Unicode, CJK, emoji, code, whitespace runs).
- **Coder:** port the BigInt arithmetic coder exactly (2²⁴ totals, freq ≥ 1, shift at 2⁴⁰ by 32,
  last symbol absorbs remainder). Tested **without the model** by feeding synthetic frequency
  tables and comparing against `coder.js`: the coder spec carries over unchanged.
- **API:** `Document { open(address), step() -> (token, bits), page(n) }`, `encode(text) ->
  address`, fingerprint of every frequency table.
- **Native CLI:** `decode <addr>`, `encode <text>`, `fingerprint`, `bench`. Generates the test
  vectors.
- **Tests:** round-trip (empty, Unicode, gibberish, cap-length), coder vectors, tokenizer vectors,
  golden decode fingerprints at 256 / 1,024 / 4,096 tokens.

## 3. WASM and worker

- `wasm32` build with SIMD128 (fixed semantics); threads optional, splitting matmuls by output row
  so results don't depend on thread count.
- **Runs in a Web Worker.** The UI thread never blocks, so the POC's per-token yield trick goes
  away. Protocol: `load` (progress), `open(addr)`, `next` (streams `{token text, bits}`), `stop`,
  `find(text)`, `selftest`. The protocol must stay backward compatible: old editions' engines
  keep being loaded by newer apps.
- **Memory budget: decided by peak memory, not speed.** Context 4,096 (cap or rolling window),
  int8 KV cache ≈ 11.5 KB/token → 47 MB (POC: ~190 MB). Weights ~140 MB. **Peak ≈ 190 MB.**
  (Figures for 135M int8; the model and format chosen in 0.5 set the real ones.)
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

## 6. Edition freeze (`v1`)

- Lock: model + revision, weight file hash, engine commit, token cap (keep 4,096 unless the spike
  says otherwise), page size, coder constants. One `EDITION` record; the app shows it.
- Upload the edition's weights and engine `.wasm` to R2 under immutable, hash-named keys
  (`editions/v1/…`). App deploys never touch them.
- Edition in the URL (`#e=v1&a=…`); the app loads the engine and weights that edition names.
- Publish the test vectors and the native CLI, so anyone can check an address offline.

## 7. App: the rest

The "not designed yet" list in design/UI.md, each a short design round then build:

- Bands: live bits-per-token instrument, document stats, the address on paper tape, about text.
- Settings screen (phosphor, font, effects) and where self-test lives.
- Swipe to turn pages on phones; focus order and screen-reader labels.
- Bundle the fonts (no Google Fonts at runtime).

## 8. Launch

Custom domain on the Cloudflare Worker, a service worker for offline use after the first visit,
a short about/how-it-works page. Check Rocket Loader and similar optimisations are off. Then:
share addresses.

## Open questions

- 135M or 360M, int8 or int4, for edition 1? (Phase 0.5.)
- Rolling context (1b): do it? (If done: W = 4,096, no cap, no deep links.)
- Memory budget: what peak is fine on the oldest phone we want to support? (Feeds 0.5.)
- Canonical vs shortest tokenization for find (DESIGN.md, known limitations): leave as is for v1?
- Borges-style hall/shelf/volume formatting of addresses: v1 or later?
