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
  ([0061](../decisions/0061-fonts-bundled-from-fontsource.md)).
- [x] States `home`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `selftest`, with surprisal shading from real per-token bits (the 14-bit ceiling checked on
  random documents: about their 95th percentile).
- [x] Layout modes (desktop, stacked, mobile), touch bar; on phones `≡` opens help until the
  bands have content.
- [ ] Scrolling: a dense page or a 2-line address doesn't fit the document area, and an address
  longer than 2 lines doesn't fit its box; both now scroll with no visible bar, so nothing shows
  there's more. Either make a page always fit, or add a scrollbar in the CRT look; the address box
  must show that it holds more than it shows. What scrolls steps a whole line at a time, not
  smoothly.
- [ ] Error state inside the normal UI (a decode failing after load): needs a small design pass.
  Until then, what couldn't be done (a malformed address, a text find can't take) takes the
  status line, in inverse video.
- [ ] Unsupported-edition warning: needs a small design pass (likely the status line or a line
  above the page).
- [ ] When it's built: delete what of `docs/ui/` the app now holds.

## To decide

- Scrolling: a page always fitting, or a scrollbar in the CRT look; how the address box shows
  there's more.

## Notes

- What the UI spec hasn't designed yet is Phase 7's ([7-app-the-rest.md](7-app-the-rest.md)).
