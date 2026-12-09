# App

The site: the Worker (`worker/`), and the app (`index.html`, `src/`), for now a skeleton page. It
shows whether the page is cross-origin isolated and the dev engine's version, and it fetches the
first 4 bytes of an R2 key. What it serves and why:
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
npm test                          # Vitest: the Worker in the Workers runtime, the app in Node
npm run e2e                       # Playwright on the built site (Chromium)
npm run deploy                    # builds and deploys; needs `npx cf auth login`
```

CI runs all but `dev` and `deploy` (`.github/workflows/app.yml`). Playwright needs its browser
once: `npx playwright install chromium`.

### The engine

The app has no engine of its own. It imports an edition's wasm-bindgen glue and `.wasm` from R2 at
runtime ([0047](../docs/decisions/0047-engine-wasm-and-glue-per-edition.md)). For the dev edition,
`tools/engine.py build` ([tools/README.md](../tools/README.md)) builds them, puts them into the
local R2 and writes their keys to `.cache/engine/dev.json`, which the app's build reads. Until it
has run, the page says the engine isn't built. Rerun it after an engine change, then reload the
page.

The engine's types are `src/engine/likely_wasm.d.ts`, which `engine.py` writes: commit it with the
engine change that changes it. CI fails if it differs from a fresh build.

### The local R2

`npm run dev`, `npm run preview` and the Playwright tests share one local R2, kept in
`.cloudflare/state/`. It starts empty apart from what `engine.py` puts there. To serve the real
GGUF, put it there from `.cache/weights/` (`python tools/weights.py download` fetches it):

```sh
npx cf r2 objects put dev/<sha256>.gguf --bucket-name likely-editions --local \
    --file ../.cache/weights/SmolLM2-135M-Q8_0.gguf --content-type application/octet-stream
```
