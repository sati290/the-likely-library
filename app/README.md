# App

The site: the Worker (`worker/`) and the app (`index.html`, `src/`), in the CRT look of
[docs/architecture.md#the-look](../docs/architecture.md#the-look). What it serves and why:
[docs/architecture.md#hosting](../docs/architecture.md#hosting).

## Commands

From `app/`, with the Node in `.node-version`. Playwright needs its browsers once:
`npx playwright install`.

```sh
npm ci
npm run dev                       # Vite, on the deployed edition: /w/ from the deployed site (below)
npm run dev:engine                # Vite in mode engine: the dev edition, with the Worker and a local R2 in workerd
npm run build                     # type check, then the site, on the deployed edition, into .cloudflare/output/
npm run preview                   # the built site, served as deployed, on the local R2
npm test                          # Vitest: the Worker in the Workers runtime; the app, the dev engine and the worker protocol in Node
npm run e2e                       # builds in mode engine, then Playwright in each browser, on the tiny model
npm run deploy                    # builds and deploys; needs `npx cf auth login`
npm run e2e:deployed              # the smoke test: Playwright on the deployed site, at LIKELY_SITE_URL
npm run e2e:preview               # the smoke test and the real model's, at LIKELY_SITE_URL (a preview's)
```

### App work

App work needs no Rust and no GGUF ([0054](../docs/decisions/0054-app-dev-on-the-deployed-edition.md)):
`npm run dev` forwards `/w/` to the deployed site, whose URL is `LIKELY_SITE_URL` in the
environment or the root's git-ignored `.env`. Without a dev engine built ([below](#the-engine)),
the tests that need it skip.

### Deploying

CI deploys main. By hand: the *deploy* workflow's *Run workflow*, or `npm run deploy` then
`npm run e2e:deployed` from a clean main. CI's settings are in the repository's `production`
environment: the secrets `CLOUDFLARE_API_TOKEN` (an account token with Workers Scripts: Edit and
Workers R2 Storage: Read) and `CLOUDFLARE_ACCOUNT_ID`, and the variable `LIKELY_SITE_URL`.

### Previews

Each pull request that changes the site gets a preview
([0062](../docs/decisions/0062-pr-previews-on-the-deployed-edition.md)). Its settings are in the
repository's `preview` environment: the same two secrets as `production`. To test one locally, set
`LIKELY_SITE_URL` to its URL and run `npm run e2e:preview`.

### The edition

Every mode serves the edition `VITE_EDITION` names in `.env.deploy`, which
`python tools/edition.py cut <edition> --update-env` sets
([tools/README.md](../tools/README.md#editionpy-cutting-an-edition)), except mode `engine`, which
serves `dev`. To try a cut edition locally, cut it with `--local-only`, then
`VITE_EDITION=<edition> npm run build` and `npm run preview`.

### The engine

For engine work, on `npm run dev:engine` and in the tests, run `python ../tools/engine.py build`
([tools/README.md](../tools/README.md#enginepy-the-engines-browser-build)) after every engine
change. To run an older build still in the local R2, set its hash as `VITE_DEV_ENGINE_HASH` in
`.env.local`.

### The local R2

`npm run dev:engine`, `npm run preview` and the Playwright tests share one local R2, in
`.cloudflare/state/`. Open the app on a GGUF in it at `/?gguf=<its sha256>&cap=256` (mode `engine`
only). `python ../tools/edition.py local dev` puts the real dev GGUF there.
