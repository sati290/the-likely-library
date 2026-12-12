# 0062. PR previews on the deployed edition; dev stays local

Status: accepted (2026-12-12) · Topic: hosting · Supersedes: —

**Decision:** each pull request that changes the site is uploaded as a Worker version under the
preview alias `pr-<number>`, never deployed, built as `npm run deploy` builds it: the deployed edition,
its engine and GGUF from R2. The e2e tests of the deployed site run on it, with one test per
browser that loads the real model once and goes through find, the self-test, the URL and a link for
another edition. What needs the tiny model or the dev engine (a missing or corrupted GGUF, the
golden documents, random, back/forward, the keys) stays on `vite preview` in the dev edition's
tests; what the preview covers leaves them.

**Why:**
- The preview runs what production will: the Worker on Cloudflare, `_headers`, the R2 binding and
  the pinned edition, before merge rather than only in the smoke test after a deploy.
- The real model's load, checked by hand until now, is checked on every pull request.
- `dev` never reaches Cloudflare ([0048](0048-deployed-site-on-v1-rc-editions.md)): no dev engine in
  the locked bucket, no second bucket, no upload with R2 credentials.
- One model load per browser keeps the cost at 145 MB a browser per run: Playwright starts each
  test with an empty Cache API.
- `cf workers versions create --preview-alias`, the CLI that deploys, so no second Cloudflare tool.

**Rejected:**
- **A preview on the dev edition**, its engine and the tiny model bundled as assets or uploaded:
  `dev` on Cloudflare, which 0048 keeps local, and a deployed-site path no frozen edition uses.
- **Every dev-edition test adjusted to the real model:** golden fingerprints, a corrupted 145 MB
  kept copy and a missing GGUF don't carry over, and each test would download the model again.
- **The real-model test after each deploy too:** the preview of the same build already ran it;
  the smoke test checks what only production has.
- **Cloudflare's Worker Previews (`cf previews deploy`):** needs a separate preview build output,
  where a version preview takes the build `npm run deploy` makes.
