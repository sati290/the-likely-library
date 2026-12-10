# 0054. App work runs on the deployed edition, its files from the deployed site

Status: accepted (2026-12-10) · Topic: hosting · Supersedes: —

**Decision:** every Vite mode serves the edition `.env.deploy` names, the one the site runs, except
mode `engine`, the only one that serves `dev`. `npm run dev` (plain `vite`) then
forwards `/w/` to the deployed site (`LIKELY_SITE_URL`) through a small dev-only Vite plugin, so app
work needs no Rust, no engine build and no GGUF on disk. Engine work runs `npm run dev:engine`
(`vite --mode engine`), on the `dev` edition and the local R2, as before; `npm run e2e` builds in
mode `engine` too. The app's tests that need an engine (Vitest's engine
and worker-protocol tests, the Playwright worker tests) skip when no dev engine is built, except in
CI, which always builds one and fails without it. Of [0048](0048-deployed-site-on-v1-rc-editions.md)
and [0053](0053-one-command-cuts-an-edition.md), only their asides that `npm run dev` serves `dev`,
and 0053's mode `deploy`, change: the default mode now does what mode `deploy` did, and
`.env.deploy` stays the file that names the deployed edition.

**Why:**
- Engine, weights and edition changes are rare; app changes are frequent. The default path should
  cost the frequent work nothing.
- The deployed edition is the engine the app ships with
  ([0048](0048-deployed-site-on-v1-rc-editions.md)), so app work tries it as users will get it.
- The deployed edition in the default mode, `dev` only in a named one: plain `vite` and `vite build`
  serve what users get, and nothing builds `dev` without asking for it, so a deploy can't.
- Forwarding to the site, rather than to R2, goes through the real Worker: its headers, ranges and
  cross-origin isolation, as deployed.
- Our own plugin, run before the Cloudflare plugin: Vite's `server.proxy` never sees `/w/`, which the
  Cloudflare plugin hands to the local Worker first ([0046](0046-cloudflare-vite-plugin.md)).
- CI still builds the dev engine and runs every test on it, so the next candidate's engine stays
  covered.

**Rejected:**
- **The dev engine by default** (`engine.py build` and the GGUF in the local R2): Rust,
  wasm-bindgen and 145 MB on every machine, for engine changes that rarely come.
- **The deployed edition's files downloaded into the local R2:** still 145 MB on disk and a setup
  step; the proxy needs neither.
- **Vite's `server.proxy`:** doesn't get `/w/` (above).
- **A remote R2 binding in dev:** needs a Cloudflare login and account access on every dev machine.
- **Only in dev, `/w/` dropped from the Worker-first routes** so Vite's proxy gets it: dev would
  route differently from production, and it depends on the plugin's internal route matching.
- **The Worker falling back to the site when the local R2 misses:** dev-only code in the production
  Worker.
- **The app's engine tests on the deployed edition's engine:** still a download, and they'd test the
  candidate rather than the next engine.
