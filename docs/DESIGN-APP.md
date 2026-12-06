# The Likely Library: app

The app around the engine: the screen, pages and navigation, and how it is built and hosted. Part
of the design ([DESIGN.md](DESIGN.md)).

## The screen

Specified in [design/UI.md](design/UI.md), with `crt.css`, `crt-layout.js` and `reference.html`
(every state, fake data) next to it. In short: a phosphor CRT terminal in the style of an 80s
library catalogue terminal; function keys that are also buttons, no typed commands; a 26-row grid
fitted to the screen; surprisal shading (a token's brightness follows its cost in bits). Pages are
*retrieved*, never written or generated. Round 1 of the design exploration is at git tag
`design-round-1`.

## Pages and navigation

- **Pages of 256 tokens, presentation only:** page size is not part of the mapping and changing it
  changes no address.
- **Cut on characters of the full decoded text,** not per page's tokens, so a character spanning
  two tokens (emoji, CJK) is never split.
- **On demand:** NEXT continues the decoder exactly where it stopped. STOP is checked between
  tokens, so a stopped page resumes on the next NEXT and matches an uninterrupted decode.
- **Prefetch, one page ahead only:** the next page is retrieved in the background while the
  reader reads the current one (a page takes longer to read than to retrieve, until deep pages).
  It never runs further, so going deep stays the reader's choice.
- **URL:** `#e=<edition>&a=<address>`, no page: shared links and reloads open page 1.
  Back/forward, PREV and ← move only within pages already retrieved; NEXT and → retrieve one page
  further. No "go to page" control anywhere.
  - **Rejected for `v1`: deep links** (`&p=<page>`). Page p means decoding every page before it,
    so a link to page 8 (about 2,000 tokens) would spin the CPU for most of a minute before
    showing anything. Maybe later, with a loading bar, at very low priority (ROADMAP, Phase 9).

### Rolling context (after launch: ROADMAP, Phase 10)

Lifts the link between context and document length: keep decoding past 4,096 tokens with a
fixed-size context. Deterministic as long as the window rule is part of the edition.
**Compatible with `v1`:** a document's first 4,096 tokens don't change, so every `v1` address
shows the same pages, and so it can come after launch (deferred from Phase 1b: before
launch it would only have added engine and UI work). Two differences, both at the cap: a
document that ran to the cap continues past it; and a found text that reaches the cap, which
`v1` encodes without end-of-text, decodes to that text plus a continuation, while finding it
again appends end-of-text and gives a new address. Texts below the cap find the same address.
**Open until then:** whether rolling context ships inside `v1` or as a new edition that declares
`v1` compatible (no "page differs" warning, the URL kept); the edition rules (DESIGN.md,
*Determinism and editions*) have no such case yet.

- **Rolling KV cache with one attention sink** (StreamingLLM style): keep the first token (token 0
  at position 0, a natural sink) plus the last W tokens, W + 1 entries in all, and evict the
  oldest window entry each step with no recomputation. Cost per token stays at the cost at
  context W: flat speed, fixed memory. A document is unchanged until its context passes W + 1
  entries.
- **RoPE:** window keys keep their absolute positions (rotated once; only distances matter). Sink
  keys are stored unrotated and rotated each step as if just before the window, so their distance
  never exceeds W. Positions grow without bound, so `sin`/`cos` are our own (f64, fixed range
  reduction) rather than a table.
- **W = 4,096,** set by memory.
- **No token cap:** documents run until end-of-text or until the reader stops pressing NEXT. Pages
  show no total (`PAGE 12`, not `12/16`), and the `limit` state goes away. Find uses the same window
  rule, so texts of any length can be found.
- **Deep links, if Phase 9 adds them, stop at the old cap:** page 1,000 would mean about 1¾ hours
  of decoding.
- **Rejected:** re-reading the last W tokens every step (W model steps per token); sliding in jumps
  (re-reading W tokens every so often, as one batched prefill each time: quality dips after each
  jump).

## Stack and hosting

- **Cloudflare Workers with static assets** (not Pages, which Cloudflare is folding into Workers):
  one `wrangler` config for the app files, an R2 binding and the response headers.
- **Weights and engines in R2, not static assets:** static assets are capped at 25 MiB per file,
  and R2 has free egress, which matters when every visitor downloads the weights.
- **Served by the Worker on the same origin** (`/w/…` reads R2), so COOP/COEP needs no CORP/CORS
  on a second origin. `Cache-Control: immutable`, range requests, and `Content-Length` so the
  boot meter shows real progress.
- **COOP/COEP on every response from day one,** R2 files included: needed for WASM threads, easy
  to set from the start, awkward to add later.
- **The GGUF is served uncompressed** (`application/octet-stream`): compression on the fly would
  drop `Content-Length` and break range requests. App assets may be compressed.
- **No byte-changing optimisations:** Rocket Loader and the like stay off.
- **Front end: TypeScript + Vite, no UI framework.** A fixed grid with about ten states is plain TS
  modules and a small state machine (app logic separate from the DOM), reusing `crt.css` and
  `crt-layout.js` (ported to TS). Vite handles module workers, `.wasm` and hashed filenames, and
  its dev server is configured to send COOP/COEP (`server.headers`); `wrangler dev` for a
  production-like check.
- **Rust → WASM via `wasm-bindgen`;** one script builds the WASM, then the app.
- **Tests:** Rust tests and test vectors for the engine (DESIGN-ENGINE.md, *Validation*); Vitest for TS
  logic (paging, URL state, state machine); Playwright for the cross-browser fingerprint check.
- **Repository:** `engine/` (Cargo workspace, crates in DESIGN-ENGINE.md; Rust pinned in
  `rust-toolchain.toml` since the engine build is part of an edition), `app/` (the front end, with
  its own `package.json`), `docs/` (these notes and the UI reference), `poc/` (kept runnable as a
  reference). Public, dual-licensed MIT OR Apache-2.0.
  - **Rejected for now: Prettier over the whole repo** (JS, HTML, CSS, JSON, YAML and Markdown,
    checked in CI, with hooks to format before a push). It was built and tested (2026-12-05), then
    dropped: a root `package.json`, a pinned Node, a CI job and two hooks are a lot of tooling
    for a repo that is mostly Rust and prose, and every edit would risk formatting diffs that
    cost review time and tokens. Rust stays under `cargo fmt`, checked in CI. Worth another look
    once `app/` has enough TypeScript to need a formatter; `deno fmt` was the alternative
    considered then.
