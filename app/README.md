# App

The site: the Worker (`worker/`), and the app (`index.html`, `src/`): a state machine
(`src/app.ts`) over the engine's Web Worker (`src/engine/worker.ts`), drawn by a thin view
(`src/view.ts`, its text from `src/screen.ts`) in the CRT look of [docs/ui/](../docs/ui/README.md) (`src/crt.css`,
`src/layout.ts`). The worker
protocol: [docs/architecture.md#contracts](../docs/architecture.md#contracts). What it serves and why:
[docs/architecture.md#hosting](../docs/architecture.md#hosting). The Worker's config is
`cloudflare.config.ts`. The buckets are set up by `tools/cloudflare.py`
([tools/README.md](../tools/README.md)).

## Commands

From `app/`, with the Node in `.node-version` (fnm or nvm pick it up). Vite, the Cloudflare Vite
plugin, the `cf` CLI, TypeScript, Vitest and Playwright are pinned in `package.json`:

```sh
npm ci
npm run dev                       # Vite, on the deployed edition: /w/ from the deployed site (below)
npm run dev:engine                # Vite in mode engine: the dev edition, with the Worker and a local R2 in workerd
npm run build                     # type check, then the site, on the deployed edition, into .cloudflare/output/
npm run preview                   # the built site, served as deployed, on the local R2
npm test                          # Vitest: the Worker in the Workers runtime; the app, the dev engine and the worker protocol in Node
npm run e2e                       # builds in mode engine, then Playwright on it in each browser it has, the worker on the tiny model
npm run deploy                    # builds and deploys; needs `npx cf auth login`
npm run e2e:deployed              # the smoke test: Playwright on the deployed site, at LIKELY_SITE_URL
npm run e2e:preview               # the smoke test and the real model's, at LIKELY_SITE_URL (a preview's)
```

CI runs all but `dev`, `dev:engine`, `deploy` and the last two on pull requests
(`.github/workflows/app.yml`), `e2e:preview` on each pull request's [preview](#previews), and
`deploy` and `e2e:deployed` from main ([below](#deploying)). Both pull request workflows start on
every pull request and skip their work when nothing they read changed, so their `app` and `preview`
jobs always report and can be required in branch protection. Playwright needs
its browsers once: `npx playwright install`.

### App work

App work needs no Rust and no GGUF ([0054](../docs/decisions/0054-app-dev-on-the-deployed-edition.md)):
`npm run dev` serves the edition `.env.deploy` names and forwards `/w/` to the deployed site
(`site-proxy.ts`), whose URL is `LIKELY_SITE_URL` in the environment or the root's `.env`. The
tests that need the engine (its own and the worker's, in Vitest and Playwright) skip without a dev
engine built ([below](#the-engine)); the rest run. CI always builds it, and there they never skip.

### Deploying

From CI (`.github/workflows/deploy.yml`) on pushes to main, or by hand from the Actions tab
(*deploy*, *Run workflow*), to the Worker's `workers.dev` URL until the site has its domain.
Its settings are in the repository's `production` environment, which deploys main only: the
secrets `CLOUDFLARE_API_TOKEN` (an account token with Workers Scripts: Edit and Workers R2
Storage: Read) and `CLOUDFLARE_ACCOUNT_ID`, and the variable `LIKELY_SITE_URL`. The same two
commands work locally, from a clean main.

The URL stays out of the repo, as R2's does
([0029](../docs/decisions/0029-r2-url-out-of-repo.md)). The smoke test reads the site's URL from `LIKELY_SITE_URL`, in the
environment or the root's git-ignored `.env` (`npm run deploy` prints it), and the edition from
`.env.deploy`, as the deploy's build does. It checks the edition the page bundles, cross-origin isolation, and the GGUF's,
`.wasm`'s and glue's headers under `/w/`; the model's load is checked on the previews.

### Previews

From CI (`.github/workflows/preview.yml`) on each pull request that changes `app/` or `editions/`,
from this repo only (a fork's gets no secrets): the site as `npm run deploy` builds it, uploaded as a
Worker version under the alias `pr-<number>` and never deployed, at `https://pr-<number>-` and the
site's `workers.dev` host ([0062](../docs/decisions/0062-pr-previews-on-the-deployed-edition.md)).
`npm run e2e:preview` runs on it: the smoke test, and `e2e/deployed/model.spec.ts`, which loads
the real model once per browser and reads on it. The dev edition's tests (`npm run e2e`) keep what
needs the tiny model or the dev engine.

Its settings are in the repository's `preview` environment: the same two secrets as `production`
(the token needs no more than Workers Scripts: Edit). The URL is the one the upload reports. Preview
URLs are on in `cloudflare.config.ts` (`previewUrls`), which takes effect with a deploy.
To try one locally, set `LIKELY_SITE_URL` to its URL and run `npm run e2e:preview`.

### The edition

The app serves one edition, bundled from its record at build time as `virtual:edition`
(`edition.ts`, [0053](../docs/decisions/0053-one-command-cuts-an-edition.md)). Every mode serves
the edition `VITE_EDITION` names in the committed `.env.deploy`, which `python tools/edition.py cut
<edition> --update-env` sets ([tools/README.md](../tools/README.md#editionpy-cutting-an-edition)),
except mode `engine`, the only one that serves `dev`: `npm run dev:engine` and `npm run e2e`'s build.
To try a cut edition locally, cut it with `--local-only`, build it with `VITE_EDITION=<edition> npm
run build` (the environment wins over `.env.deploy`), then `npm run preview`.

### The engine

The app imports an edition's engine from R2 at runtime
([0047](../docs/decisions/0047-engine-wasm-and-glue-per-edition.md)). For engine work, on `npm run dev:engine` and in the tests, run
`python ../tools/engine.py build` ([tools/README.md](../tools/README.md#enginepy-the-engines-browser-build))
after every engine change; it sets `VITE_DEV_ENGINE_HASH` in `.env.local`, which Vite picks up
(`npm run dev:engine` restarts by itself). To run an older build still in the local R2, set its hash
there. Commit the `src/engine/likely_wasm.d.ts` it writes.

### The local R2

`npm run dev:engine`, `npm run preview` and the Playwright tests share one local R2, kept in
`.cloudflare/state/`. It starts empty apart from what `engine.py` puts there, and the tiny test
model, which the Playwright tests put there as a dev GGUF (`e2e/setup.ts`). Open the app on it at
`/?gguf=<its sha256>&cap=256`, which only mode `engine` reads. To
serve the real GGUF, `python ../tools/edition.py local dev` downloads it and puts it there ([tools/README.md](../tools/README.md#editionpy-cutting-an-edition)).
