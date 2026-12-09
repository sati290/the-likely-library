# 0046. The Cloudflare Vite plugin, with `cloudflare.config.ts`

Status: accepted (2026-12-09) · Topic: hosting · Supersedes: —

**Decision:** the app is built and served with `@cloudflare/vite-plugin` 2, which runs the
Worker and a local R2 in workerd under `vite dev` and `vite preview`. The Worker's config moves from
`wrangler.jsonc` to `cloudflare.config.ts`, the format the plugin and the `cf` CLI read, and
deploys go through `cf deploy`. Where [0028](0028-cloudflare-py.md) and
[0029](0029-r2-url-out-of-repo.md) say `wrangler.jsonc`, it's now this file; their decisions stand.

**Why:**
- One dev server, on one origin, running the real Worker with its R2 binding: `/w/` and the app
  behave as deployed ([0041](0041-one-worker-same-origin.md)).
- `vite preview` serves the built site in workerd with `public/_headers` applied, so the Playwright
  tests run against what gets deployed.
- Plugin 2 reads only `cloudflare.config.ts`. Moving now, while the config is a few lines, is cheaper
  than moving later.

**Rejected:**
- **Plugin 1.x, keeping `wrangler.jsonc`:** a major version behind from the start, with the move
  still to come.
- **Plain Vite proxying `/w/` to `wrangler dev`:** two processes on two ports, and the isolation
  headers set in both.
