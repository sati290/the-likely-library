# Hosting and front-end stack

How the site is served (Cloudflare Worker, R2) and what the front end is built with.

## Cloudflare Worker

Status: planned (Phase 2.5). Why: [0027](../decisions/0027-cloudflare-workers-r2.md).

- **Workers with static assets:** one `wrangler.jsonc` for the app files, an R2 binding, the
  response headers, and the custom domain with its DNS record.
- **R2 served by the Worker on the same origin** (`/w/…` reads R2). `Cache-Control: immutable`,
  range requests, and `Content-Length` so the boot meter shows real progress.
- **COOP/COEP on every response,** R2 files included.
- **The GGUF is served uncompressed** (`application/octet-stream`). App assets may be compressed.
- **No byte-changing optimisations:** Rocket Loader and the like stay off.
- Adding the DNS zone is a one-time step done by hand.

## R2

Two buckets, set up by `tools/cloudflare.py` (usage: `tools/README.md`; why a script:
[0028](../decisions/0028-cloudflare-py.md)):

- **`likely-editions`**, public on its r2.dev URL: each published GGUF as `<edition>/<sha256>.gguf`
  with its source's license as `<sha256>.LICENSE`; from Phase 6 also the engine `.wasm`.
- **`likely-sources`**, private: every file of a published GGUF's source as `<sha256>`.
- Each bucket has an indefinite lock on all of it, so nothing in it can be overwritten or deleted
  ([editions.md#where-editions-live](editions.md#where-editions-live)). The setup script is
  idempotent: every step creates if missing or sets the whole value.
- Each object's metadata says what it is: its name, SHA-256, license, source repo and commit, and
  the edition record; `Content-Disposition` gives its name back.
- **R2's URL and keys aren't in the repo.** The tools read `LIKELY_R2_URL` and the upload keys from
  the environment or a git-ignored `.env` at the root; CI gets the URL as a repository variable.
  Why: [0029](../decisions/0029-r2-url-out-of-repo.md).

## Front end

Status: planned (Phase 4). Why: [0030](../decisions/0030-typescript-vite.md).

- **TypeScript + Vite, no UI framework.** Plain TS modules and a small state machine (app logic
  separate from the DOM), reusing `crt.css` and `crt-layout.js` (ported to TS) from
  [../ui/](../ui/README.md). Vite's dev server sends COOP/COEP (`server.headers`); `wrangler dev`
  for a production-like check.
- **Rust → WASM via `wasm-bindgen`;** one script builds the WASM, then the app.
- **Tests:** Rust tests and vectors for the engine ([validation.md](validation.md)); Vitest for TS
  logic (paging, URL state, state machine); Playwright for the cross-browser fingerprint check.
- **Formatting:** `cargo fmt` for Rust, checked in CI; nothing for the rest yet
  ([0031](../decisions/0031-no-prettier.md)).
