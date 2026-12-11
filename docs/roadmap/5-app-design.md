# Phase 5: app design

## Why

The bare app proves the loop; this phase gives it the look. The design is in
[ui/](../ui/README.md): the UI spec, `reference.html` to match, and `crt.css` and `crt-layout.js` to
reuse (the layout ported to TS). It lives until the real UI is built, then goes. A new view over
the bare app's state machine, which stays as it is.

## Tasks

- [ ] **Deploys from CI**, first, replacing the deploys by hand
  ([app/README.md](../../app/README.md#deploying)): a version, the smoke test on its preview URL,
  then the deploy ([0060](../decisions/0060-ci-deploys-version-then-promote.md)). Check first that
  the version's preview URL serves as the live one does (preview URLs on, `_headers`, `/w/` through
  the Worker); then the token and the `production` environment, set up by hand; then the workflow,
  with architecture.md's hosting and app/README.md's deploying updated.
- [ ] Boot screen with the real download meter.
- [ ] States `home`, `loading`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `selftest`, `error`, with surprisal shading from real per-token bits (tune the 14-bit ceiling
  here).
- [ ] Layout modes (desktop, stacked, mobile), touch bar.
- [ ] **Prefetch the next page in the background,** one page ahead only, while the reader reads the
  current one ([0059](../decisions/0059-prefetch-one-page-ahead.md)), in the state machine with its
  Vitest tests.
- [ ] Error state inside the normal UI (a decode failing after load): needs a small design pass.
- [ ] Unsupported-edition warning: needs a small design pass (likely the status line or a line
  above the page).
- [ ] When it's built: delete what of `docs/ui/` the app now holds.

## To decide

- The surprisal shading's ceiling (14 bits in the reference), against real per-token bits.

## Notes

- What the UI spec hasn't designed yet is Phase 7's ([7-app-the-rest.md](7-app-the-rest.md)).
