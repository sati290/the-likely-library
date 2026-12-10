# Phase 4: bare app (no CSS)

## Why

The whole loop, unstyled: plain HTML elements, browser defaults, no `crt.css`. The point is to
prove the engine, the worker, the hosting and the app logic together before any design work.

## Tasks

- [ ] **Cut `v1-rc1`, and how an edition is deployed**
  ([0048](../decisions/0048-deployed-site-on-v1-rc-editions.md)), first, on Phase 3's final API:
  - `editions/v1-rc1.toml`, pinning the GGUF and the golden engine build's hash;
  - the tooling to put an edition into R2: the GGUF under `v1-rc1/` (`weights.py upload --edition`)
    and the engine's `.wasm` and glue (`engine.py` builds `dev` into the local R2 only so far);
  - the app reading an edition's engine hash from its record (moved here from Phase 6), and a
    deploy choosing which edition it serves (see To decide).

  `dev` stays local. A later change to the engine's numerics or API is `v1-rc2`, the same way.
- [ ] Served from Cloudflare (`npm run dev`, then a real deploy of `v1-rc1`): app from static
  assets, weights and the engine's `.wasm` and glue from R2 through the Worker, with COOP/COEP.
- [ ] Load: download with progress, Cache API, hash check. A failed load, whatever the error
  (`Download`, `File`, `Memory`, `Trap`), goes to an error screen whose retry spawns a new worker
  ([0052](../decisions/0052-only-find-slot-fallible.md)); shown as text.
- [ ] **After a trap** (`Trap` while reading): a new worker, the load again, the address reopened
  and decoded back to the reader's page. A find failed as `Memory` turns find off for the session
  with a message; the open document goes on.
- [ ] Open an address, a random document (2,048 random bits from `crypto.getRandomValues`, a
  410-character address), find a text and open its address; Prev / Next / Stop; end-of-text, and
  the token limit. A token can hold part of a UTF-8 character, so the
  byte stream goes through a streaming `TextDecoder`.
- [ ] **Pages and URL:** back/forward, keyboard keys, cuts on characters. Prefetch waits for
  Phase 5. The URL carries the edition: `e=dev` locally, `e=v1-rcN` deployed; Phase 6 makes it
  `v1`.
- [ ] Per-token bits available to the page (a plain number or `title` is enough here).
- [ ] **App logic separate from the DOM:** a state machine (states as in
  [ui/README.md](../ui/README.md)) plus a thin view. Phase 5 swaps the view; the logic, tested with
  Vitest, stays.
- [ ] **Self-test**, last: the PoC's, at first. It encodes a fixed sample sentence, decodes its
  address, passes if the text and the shortest address come back, and shows the coder fingerprint
  to compare across browsers ([research/poc.md](../research/poc.md)). See To decide.

**Done when:** on the deployed site, in Chrome, Firefox and Safari, a shared link opens the same
document with the same self-test fingerprint, and find → open round-trips.

## To decide

- **Pages and URL** (the plan so far): pages of 256 tokens, presentation only, so page size changes
  no address; the URL is `#e=<edition>&a=<address>` with no page, so shared links and reloads open
  page 1.
  - Rejected for `v1`: deep links (`&p=<page>`). A page deep in a document can only be shown by
    decoding every page before it: page 8 (about 2,000 tokens) would spin the CPU for most of a
    minute. Maybe later ([9-deep-links.md](9-deep-links.md)).
- **How an edition is deployed:** how the app gets an edition's record (bundled from
  `editions/*.toml` at build time, or fetched), how a deploy picks the edition it serves (a build
  variable, or the newest record), and whether the engine's golden build and upload are
  `engine.py` commands or a tool of their own.
- **Self-test:** where its decode runs. Open and find have separate slots
  ([0049](../decisions/0049-find-slot-on-demand.md)): the open document's decoder (the document is
  then decoded again from its start), find's slot turned into a decoder and back (an engine API
  change), or a temporary decoder (about 50 MB more for the rest of the session). Also, whether it
  checks golden values from the edition rather than only printing a fingerprint.
