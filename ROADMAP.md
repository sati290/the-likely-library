# The Likely Library: implementation roadmap

From the POC to the real app. The POC settled what the library *is* (the mapping, determinism rules,
paging) and how it *looks* (`design/`). What's left is a new engine, the app on top of it, and a
first edition that never changes once published.

Background: [DESIGN.md](DESIGN.md) (mapping, determinism, why a new engine) and
[design/UI.md](design/UI.md) (the screen and every state).

## The one rule that shapes the plan

**An edition is frozen the moment its first address is shared.** Model weights, quantization,
every kernel's operation order, `exp`, the tokenizer, the coder constants and the token cap all
define it. So the plan front-loads everything that touches numerics, proves it bit-identical across
platforms, and only then builds UI on top. UI work can change forever; engine work after the freeze
means a new edition.

## Phases at a glance

| # | Phase | Ends with | Gate |
|---|---|---|---|
| 0 | Decisions and setup | Repo layout, open questions answered | — |
| 1 | Engine spike | Go / no-go on our own Rust engine | **Go/no-go** |
| 2 | Engine core | Native CLI that decodes and encodes, test vectors | Tests green natively |
| 3 | WASM and worker | Engine in a Web Worker, bit-identical to native | **Cross-browser identical** |
| 4 | App: core loop | The `design/` states, wired to the real engine | Usable end to end |
| 5 | Edition freeze | `v1` constants fixed, weights hosted, vectors published | **Freeze** |
| 6 | App: the rest | Bands, settings, self-test entry, a11y, swipe | — |
| 7 | Launch | Public site | — |

Phases 4 and 6 can overlap with 2–3 against a fake engine (the worker protocol is the seam).

## 0. Decisions and setup

- **Repo.** Recommendation: keep this repo, add `engine/` (Rust crate, native + WASM targets) and
  `app/` (the real front end); move the POC to `poc/` so it still runs as a reference.
- **Model for edition 1.** SmolLM2-135M (known speed) vs 360M (better text, ~2.7× slower). Decide
  after the spike's numbers; the engine shouldn't care beyond config.
- **Weights source.** Requantize from the original `HuggingFaceTB/SmolLM2-135M` safetensors at a
  pinned revision, not from the ONNX export.
- **Hosting.** Static site plus a weights file on our own host/CDN (immutable URL, content hash in
  the edition). Threads need COOP/COEP headers, so the host must be able to send them.

## 1. Engine spike (go/no-go)

As planned in DESIGN.md, kept small and throwaway-friendly:

1. `runq.c`-style forward pass for SmolLM2 in Rust: RMSNorm, RoPE, GQA, SwiGLU; int8 weights with
   per-group scales; KV cache that lives in WASM memory and is appended in place.
2. Logits close to the f32 reference (top-k agreement, KL on a few hundred tokens); native vs
   WASM in Chrome and Firefox **bit-identical**.
3. ms/token at context 16 / 1,024 / 4,096, 1 and 4 threads, against the POC table.

**Go** if WASM 1-thread stays roughly flat with depth (target: ≤ 30 ms/token at 4,096, vs ~70+ now)
and bits match. **No-go** falls back to llama.cpp/ggml in WASM (DESIGN.md, second choice).

## 2. Engine core

One crate, `no_std`-friendly numerics, no libm on the coding path.

- **Numerics module:** our own `exp` (port of `coder.js`'s `dexp`), softmax, RMSNorm, fixed
  reduction order everywhere. No FMA contraction, no relaxed SIMD, no per-CPU code paths.
- **Quantization of weights:** our own file format: header (edition, shapes, hashes) + int8
  blocks + scales. A small `requant` tool produces it from safetensors.
- **Activation quantization:** per-row, within one token, in a fixed order. This makes a batched
  prefill identical to one-token-at-a-time steps (the POC's dynamic quantization was per-batch,
  which forced one token per call). Verify it; if true, **find gets batched and much faster**.
- **Tokenizer:** byte-level BPE + the pre-tokenizer regex, vocab 49,152; test vectors against
  HF `tokenizers` (Unicode, CJK, emoji, code, whitespace runs).
- **Coder:** port the BigInt arithmetic coder exactly (2²⁴ totals, freq ≥ 1, shift at 2⁴⁰ by 32,
  last symbol absorbs remainder). Tested **without the model** by feeding synthetic frequency
  tables and comparing against `coder.js` — the coder spec carries over unchanged.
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
  `find(text)`, `selftest`. Same messages from a **fake engine** for UI work.
- **Memory budget:** int8 KV cache ≈ 11.5 KB/token → ~47 MB at 4,096 (POC: ~190 MB). Weights
  ~140 MB. Keep 4 documents' state, evict LRU; regenerate on return (deterministic).
- **Cross-platform check in CI:** native vs Node (WASM) vs headless Chrome and Firefox, same
  fingerprints. Safari checked by hand until automated (WebKit via Playwright).

## 4. App: core loop

Build on `design/crt.css` and `design/crt-layout.js` as they are; match `design/reference.html`.

- Boot screen with real download progress; weights cached (Cache API) and verified by hash.
- States `home`, `loading`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `error`, with surprisal shading from real per-token bits (tune the 14-bit ceiling here).
- URL `#a=<address>&p=<page>`, deep links, back/forward, keyboard and touch bar.
- Paging on characters of the full text (no split emoji/CJK), as in the POC.
- **Prefetch the next page in the background** while the reader reads the current one.
- Error state inside the normal UI (a decode failing after load) — needs a small design pass.

## 5. Edition freeze (`v1`)

- Lock: model + revision, weight file hash, engine commit, token cap (keep 4,096 unless the spike
  says otherwise), page size, coder constants. One `EDITION` record; the app shows it.
- Publish the test vectors and the native CLI, so anyone can check an address offline.
- Decide what a future edition means for old links: recommendation, the edition goes in the URL
  (`#e=v1&a=…`), and the site keeps serving old editions' weights and engine builds.

## 6. App: the rest

The "not designed yet" list in design/UI.md, each a short design round then build:

- Bands: live bits-per-token instrument, document stats, the address on paper tape, about text.
- Settings screen (phosphor, font, effects) and where self-test lives.
- Swipe to turn pages on phones; focus order and screen-reader labels.
- Bundle the fonts (no Google Fonts at runtime).

## 7. Launch

Static deploy with COOP/COEP, weights on an immutable URL, a service worker for offline use after
the first visit, a short about/how-it-works page. Then: share addresses.

## Open questions

- 135M or 360M for edition 1? (After the spike.)
- Lower the cap to 2,048 if deep pages are still slow, or keep 4,096?
- Canonical vs shortest tokenization for find (DESIGN.md, known limitations): leave as is for v1?
- Borges-style hall/shelf/volume formatting of addresses: v1 or later?
