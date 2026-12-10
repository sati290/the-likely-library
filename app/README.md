# App

The site: the Worker (`worker/`), and the app (`index.html`, `src/`), for now a skeleton page
(`src/main.ts`) that drives the engine's Web Worker (`src/engine/worker.ts`) by hand. The worker
protocol: [docs/architecture.md#contracts](../docs/architecture.md#contracts). What it serves and why:
[docs/architecture.md#hosting](../docs/architecture.md#hosting). The Worker's config is
`cloudflare.config.ts`. The buckets are set up by `tools/cloudflare.py`
([tools/README.md](../tools/README.md)).

## Commands

From `app/`, with the Node in `.node-version` (fnm or nvm pick it up). Vite, the Cloudflare Vite
plugin, the `cf` CLI, TypeScript, Vitest and Playwright are pinned in `package.json`:

```sh
npm ci
python ../tools/engine.py build   # the dev engine, into the local R2 (below)
npm run dev                       # Vite, with the Worker and a local R2 in workerd
npm run build                     # type check, then the site into .cloudflare/output/
npm run preview                   # the built site, served as deployed, on the local R2
npm test                          # Vitest: the Worker in the Workers runtime; the app, the dev engine and the worker protocol in Node
npm run e2e                       # Playwright on the built site in each browser it has, the worker on the tiny model
npm run deploy                    # builds in mode `deploy` and deploys; needs `npx cf auth login`
npm run e2e:deployed              # Playwright on the deployed site, at LIKELY_SITE_URL
```

CI runs all but `dev`, `deploy` and `e2e:deployed` (`.github/workflows/app.yml`). Playwright needs its browsers
once: `npx playwright install`.

### Deploying

By hand, from a clean main, to the Worker's `workers.dev` URL, until the site has its domain:
`npm run deploy`, then `npm run e2e:deployed`. The URL stays out of the repo, as R2's does
([0029](../docs/decisions/0029-r2-url-out-of-repo.md)). The smoke test reads the site's URL from `LIKELY_SITE_URL`, in the
environment or the root's git-ignored `.env` (`npm run deploy` prints it), and the edition from
`.env.deploy`, as the deploy's build does. It checks the edition the page bundles, cross-origin isolation, and the GGUF's,
`.wasm`'s and glue's headers under `/w/`, but not a model load: check that by hand on the page.

### The edition

The app serves one edition, bundled from its record at build time as `virtual:edition`
(`edition.ts`, [0053](../docs/decisions/0053-one-command-cuts-an-edition.md)). Every mode serves
`dev`, except `deploy`: `npm run deploy` serves the edition `VITE_EDITION` names in the committed
`.env.deploy`, which `python tools/edition.py cut <edition> --update-env` sets
([tools/README.md](../tools/README.md#editionpy-cutting-an-edition)). To try a cut edition
locally, cut it with `--local-only`, build it with `VITE_EDITION=<edition> npx vite build --mode
deploy` (the environment wins over `.env.deploy`), then `npm run preview`.

### The engine

The app imports an edition's engine from R2 at runtime
([0047](../docs/decisions/0047-engine-wasm-and-glue-per-edition.md)). For the dev edition, run
`python ../tools/engine.py build` ([tools/README.md](../tools/README.md#enginepy-the-engines-browser-build))
after every engine change; it sets `VITE_DEV_ENGINE_HASH` in `.env.local`, which Vite picks up
(`npm run dev` restarts by itself). To run an older build still in the local R2, set its hash
there. Commit the `src/engine/likely_wasm.d.ts` it writes.

### The local R2

`npm run dev`, `npm run preview` and the Playwright tests share one local R2, kept in
`.cloudflare/state/`. It starts empty apart from what `engine.py` puts there, and the tiny test
model, which the Playwright tests put there as a dev GGUF (`e2e/setup.ts`; load it on the skeleton
page with a cap of 256). To serve the real
GGUF, put it there from `.cache/weights/` (`python tools/weights.py download` fetches it):

```sh
npx cf r2 objects put dev/<sha256>.gguf --bucket-name likely-editions --local \
    --file ../.cache/weights/SmolLM2-135M-Q8_0.gguf --content-type application/octet-stream
```
