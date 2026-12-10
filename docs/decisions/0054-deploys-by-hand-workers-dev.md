# 0054. Until launch, deploys run by hand on workers.dev, checked by a smoke test

Status: accepted (2026-12-10) · Topic: hosting · Supersedes: —

**Decision:** before the custom domain, the site is deployed by hand with `npm run deploy` from a
clean main, to the Worker's default `workers.dev` URL. That URL stays out of the repo, as
`LIKELY_SITE_URL` in the root's git-ignored `.env`, like R2's
([0029](0029-r2-url-out-of-repo.md)). After each deploy, `npm run e2e:deployed` checks the live
site in each browser: cross-origin isolation, the edition the deploy bundled, and its files under
`/w/` with their headers, but only a few bytes of the GGUF.

**Why:**
- Deploys are rare: after a cut, or when the app changes enough to show someone. One command
  from main is enough, and it needs no Cloudflare token in CI.
- The `workers.dev` URL is temporary and deployment-specific. The custom domain will be the site
  itself, and it goes in the config.
- The smoke test checks what only the real hosting can break: headers, content types, range
  requests, and the edition the deploy bundled. It's fast, and it doesn't download 145 MB each run.
  Loading the model is checked by hand, and it was the same as local dev for `v1-rc1`.

**Rejected:**
- **Deploying from CI on every merge to main:** a Cloudflare API token as a repository secret, and
  a public deploy for every merge, while the site is an unstyled page shown to a few people by link.
- **The `workers.dev` URL in the README or the config:** it would outlive the switch to the custom
  domain in the repo's history.
- **A smoke test that loads the model, opens and finds:** minutes per browser and 145 MB per run,
  for what the local e2e tests already cover on the same engine.
