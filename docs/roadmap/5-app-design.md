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
- [x] Scrolling by whole rows, with a TUI scrollbar in the document area and the boxes
  ([0063](../decisions/0063-scroll-by-rows-with-a-tui-scrollbar.md)).
- [ ] Error state inside the normal UI (a decode failing after load): needs a small design pass.
  Until then, what couldn't be done (a malformed address, a text find can't take) takes the
  status line, in inverse video.
- [ ] Unsupported-edition warning: needs a small design pass (likely the status line or a line
  above the page).
- [ ] Find and the address box, from play-testing: on phones FIND is clearly lit while find mode
  is on, since it's a toggle; the find box is bigger, or grows with its text past 2 lines; F2
  finds on the find page; the address box takes only address characters, so mashing keys makes
  a "random" address.
- [ ] Reading, from play-testing: a mark at the foot of each page that goes on (such as `...`),
  distinct from the text; after the end of text, the address dimmed past the digits the
  document used.
- [ ] Copy and feedback, from play-testing: reword "Brighter words cost more bits."; the edition
  in the middle of the header; something moving during the long wait for the next page after
  a self-test, so it doesn't look frozen.
- [ ] When it's built: delete what of `docs/ui/` the app now holds.

## To decide

- F2 on the find page: [ui/](../ui/README.md) has ENTER find and F2 open the found address; F2
  finding means F2 then has two jobs, or opening moves elsewhere.
- The page's continuation mark: how it stays distinct from text that could contain it.
- Dimming the address after the end of text: whether the engine can report how many digits
  decoding read.

## Notes

- What the UI spec hasn't designed yet is Phase 7's ([7-app-the-rest.md](7-app-the-rest.md)).
