# Phase 8: launch

## Why

The public site: everything up to here can be shown to a few people by link; this makes it a place
to send anyone.

## Tasks

- [ ] Custom domain on the Cloudflare Worker (name: *The Likely Library* for now, may change).
- [ ] A service worker for offline use after the first visit.
- [ ] A short about/how-it-works page.
- [ ] Check Rocket Loader and similar optimisations are off.
- [ ] Limits on `/w/` (rate limiting, or Cloudflare's bot rules), against repeated downloads of
  the 145 MB GGUF; the Worker's own requests under `/w/` count against its quota.
- [ ] Whether deploys move to CI on merge, with the domain in the config (by hand until then:
  [app/README.md](../../app/README.md#deploying)).
- [ ] Check the notices are complete: `THIRD_PARTY_NOTICES` matches what actually ships
  (regenerate the crate list, fonts, ggml if ported), the model license sits next to the weights in
  R2, and the about band credits the model.
- [ ] Check Safari by hand, since CI's WebKit isn't Safari
  ([validation](../architecture.md#validation)): the golden documents and a find.
- [ ] Then: share addresses.

## To decide

- The name and the domain.
- The open questions in the roadmap (offensive content, privacy statement), if not settled earlier.
