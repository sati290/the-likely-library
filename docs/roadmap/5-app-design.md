# Phase 5: app design

## Why

The bare app proves the loop; this phase gives it the look. The design is in
[ui/](../ui/README.md): the UI spec, `reference.html` to match, and `crt.css` and `crt-layout.js` to
reuse (the layout ported to TS). It lives until the real UI is built, then goes. A new view over
the bare app's state machine, which stays as it is.

## Tasks

- [x] **Deploys from CI**, first, replacing the deploys by hand
  ([app/README.md](../../app/README.md#deploying)): from main when `app/` or `editions/` changes,
  or by hand from the Actions tab, with the smoke test (`npm run e2e:deployed`) after each one.
- [x] Boot screen with the real download meter, and the load's error screen, in the CRT shell
  (`app/src/crt.css`, `app/src/layout.ts`), VT323 bundled
  ([0061](../decisions/0061-fonts-bundled-from-fontsource.md)). The reading states are still the
  bare sections, inside the screen.
- [ ] States `home`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `selftest`, with surprisal shading from real per-token bits (tune the 14-bit ceiling
  here).
- [ ] Layout modes (desktop, stacked, mobile), touch bar.
- [ ] Error state inside the normal UI (a decode failing after load): needs a small design pass.
- [ ] Unsupported-edition warning: needs a small design pass (likely the status line or a line
  above the page).
- [ ] When it's built: delete what of `docs/ui/` the app now holds.

## To decide

- The surprisal shading's ceiling (14 bits in the reference), against real per-token bits.

## Notes

- What the UI spec hasn't designed yet is Phase 7's ([7-app-the-rest.md](7-app-the-rest.md)).
