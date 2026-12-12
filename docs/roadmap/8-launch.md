# Phase 8: launch

## Why

The public site: everything up to here can be shown to a few people by link; this makes it a place
to send anyone.

## Tasks

- [ ] Security review of the whole site: the Worker and its routes, `/w/` and R2 access, the
  headers (cross-origin isolation, CSP), what the URL and find accept as input, secrets and CI
  deploy permissions, and dependencies.
- [ ] Performance check on a mid-range phone and a desktop: first load (app, engine, the 145 MB
  GGUF), time to the first page, page and find speed, memory, and repeat visits from cache.
- [ ] Finalize the name (*The Likely Library* for now) and rename it wherever it appears.
- [ ] Custom domain on the Cloudflare Worker.
- [ ] A service worker for offline use after the first visit.
- [ ] A short about/how-it-works page.
- [ ] Check Rocket Loader and similar optimisations are off.
- [ ] Limits on `/w/` (rate limiting, or Cloudflare's bot rules), against repeated downloads of
  the 145 MB GGUF; the Worker's own requests under `/w/` count against its quota.
- [ ] Check the notices are complete: `THIRD_PARTY_NOTICES` matches what actually ships
  (regenerate the crate list, fonts, ggml if ported), the model license sits next to the weights in
  R2, and the about band credits the model.
- [ ] Check Safari by hand, since CI's WebKit isn't Safari
  ([validation](../architecture.md#validation)): the golden documents and a find.
- [ ] Then: share addresses.

## To decide

- The domain.
- What counts as fast enough for each performance measure.
- The open questions in the roadmap (offensive content, privacy statement), if not settled earlier.
