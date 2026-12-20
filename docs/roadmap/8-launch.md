# Phase 8: launch

## Why

The public site: everything up to here can be shown to a few people by link; this makes it a place
to send anyone.

## Tasks

- [ ] Security review, with two focuses:
  - Cloudflare credentials: no way to read them or act with them (above all, upload to or
    overwrite R2): the API token's scope, where CI keeps it and which workflows and PR previews
    can use it, the Worker's bindings and routes, and dependencies.
  - DoS: the site runs on a plan with limited usage, so check how cheaply anyone can use up its
    requests, CPU or R2 operations, starting with the `/w/` limits below.
- [ ] Performance check of the page load, with Lighthouse run by hand (not in CI) under its emulated
  mobile and desktop conditions: time to the loading screen, blocking time and layout shift, first
  visit and repeat visit from cache. Fast enough means Lighthouse's default "good" thresholds, for
  the performance score and for the time to the loading screen (FCP and LCP).
- [ ] Finalize the name (*The Likely Library* for now) and rename it wherever it appears.
- [ ] Custom domain on the Cloudflare Worker.
- [ ] A service worker for offline use after the first visit.
- [ ] A short about/how-it-works page.
- [ ] Check Rocket Loader and similar optimisations are off.
- [ ] Limits on `/w/` (rate limiting, or Cloudflare's bot rules), against repeated downloads of
  the 145 MB GGUF; the Worker's own requests under `/w/` count against its quota.
- [ ] Check the notices are complete: `THIRD_PARTY_NOTICES` matches what actually ships
  (regenerate the crate list, fonts, ggml if ported), the model license sits next to the weights in
  R2, and the about line (in options on phones) credits the model.
- [ ] Check Safari by hand, since CI's WebKit isn't Safari
  ([validation](../architecture.md#validation)): the golden documents and a find.
- [ ] An exploratory test session on the deployed site, on desktop and phone, its findings
  fixed or added as tasks.
- [ ] Then: share addresses.

## To decide

- The domain.
- The open questions in the roadmap (offensive content, privacy statement), if not settled earlier.
