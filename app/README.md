# App

The site: for now the Worker (`worker/`) and a placeholder page (`public/`); the app itself comes
in Phase 4. Static assets are served directly, with `public/_headers`; the Worker serves the public
R2 bucket `likely-editions` under `/w/<key>`, on the same origin. Both are cross-origin isolated. What it serves and why:
[docs/architecture.md#hosting](../docs/architecture.md#hosting). The buckets themselves are set up
by `tools/cloudflare.py` ([tools/README.md](../tools/README.md)).

## Commands

From `app/`, with the Node in `.node-version` (fnm or nvm pick it up). Wrangler and Vitest are
pinned in `package.json`:

```sh
npm ci
npm test                      # the Worker in the Workers runtime, on a local R2 (CI runs it)
npm run dev                   # http://localhost:8787, on a local R2
npm run deploy                # needs `npx wrangler login`
```

`npm run dev` starts with an empty local R2 (kept in `.wrangler/`). To serve the real GGUF, put it
there from `.cache/weights/` (`python tools/weights.py download` fetches it):

```sh
npx wrangler r2 object put likely-editions/dev/<sha256>.gguf --local \
    --file ../.cache/weights/SmolLM2-135M-Q8_0.gguf --content-type application/octet-stream
```

The page at `/` shows whether it's cross-origin isolated and fetches the first 4 bytes (`GGUF`) of
the key it's given, with the response's headers.
