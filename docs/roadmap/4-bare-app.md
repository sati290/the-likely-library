# Phase 4: bare app (no CSS)

## Why

The whole loop, unstyled: plain HTML elements, browser defaults, no `crt.css`. The point is to
prove the engine, the worker, the hosting and the app logic together before any design work.

## Tasks

- [x] How an edition is cut and deployed: `tools/edition.py cut`, the record bundled into the app,
  `app/.env.deploy` ([0053](../decisions/0053-one-command-cuts-an-edition.md)); and
  `editions/v1-rc1.toml`, written up to its engine.
- [x] **Cut `v1-rc1`** on Phase 3's final API, with `python tools/edition.py cut v1-rc1 --update-env`
  from main. A later change to the engine's numerics or API is `v1-rc2`, the same way.
- [x] Served from Cloudflare (`npm run dev`, then a real deploy of `v1-rc1`): app from static
  assets, weights and the engine's `.wasm` and glue from R2 through the Worker, with COOP/COEP.
  Deployed by hand from main to `workers.dev`, checked by `npm run e2e:deployed`
  ([app/README.md](../../app/README.md#deploying)). For now only: CI deploys wait for Phase 5 and the
  domain for Phase 8, and the smoke test leaves the model load to a check by hand (145 MB a run).
- [ ] **App dev workflow:** what `npm run dev` runs the app against by default, decided and
  built. See To decide.
- [ ] Load: download with progress, Cache API, hash check. A failed load, whatever the error
  (`Download`, `File`, `Memory`, `Trap`), goes to an error screen whose retry spawns a new worker
  ([0052](../decisions/0052-only-find-slot-fallible.md)); shown as text.
- [ ] **A trap while reading** (`Trap` from open, next or find) goes to the same error screen. A
  find failed as `Memory` turns find off for the session with a message; the open document goes
  on.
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

- **App dev workflow:** app work mostly doesn't touch the engine. Options:
  - A local engine: `tools/engine.py build` into the local R2, plus the 145 MB GGUF put there by
    hand. That's what it is today; it needs Rust, wasm-bindgen and the GGUF on every machine.
  - A deployed edition: `npm run dev` on `v1-rcN`, its `.wasm`, glue and GGUF from R2. That would
    be fetched into the local R2, or proxied from the deployed site. Then no Rust is needed, and
    engine work switches to `dev` explicitly.
  - Which one is the default. How the local R2 gets the GGUF (a script rather than the README's
    `cf r2 objects put`). Whether the tests stay on the dev engine.
- **Pages and URL** (the plan so far): pages of 256 tokens, presentation only, so page size changes
  no address; the URL is `#e=<edition>&a=<address>` with no page, so shared links and reloads open
  page 1.
  - Rejected for `v1`: deep links (`&p=<page>`). A page deep in a document can only be shown by
    decoding every page before it: page 8 (about 2,000 tokens) would spin the CPU for most of a
    minute. Maybe later ([9-deep-links.md](9-deep-links.md)).
- **Self-test:** where its decode runs. Open and find have separate slots
  ([0049](../decisions/0049-find-slot-on-demand.md)): the open document's decoder (the document is
  then decoded again from its start), find's slot turned into a decoder and back (an engine API
  change), or a temporary decoder (about 50 MB more for the rest of the session). Also, whether it
  checks golden values from the edition rather than only printing a fingerprint.
