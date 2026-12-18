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
- [x] Error popup inside the normal UI (the engine stopping after the load)
  ([0064](../decisions/0064-error-popup-after-the-load.md)).
- [x] Unsupported-edition warning: a line at the top of home ([ui/](../ui/README.md#states)).
- [x] Find and the address box, from play-testing: on phones FIND is lit while find is on; the
  find box grows to 5 lines; F2 finds, then opens the result; the address box takes only address
  characters ([ui/](../ui/README.md#the-screen)).
- [x] Copy and feedback, from play-testing: reword "Brighter words cost more bits."; the edition
  in the middle of the header; something moving during the long wait for the next page after
  a self-test, so it doesn't look frozen.
- [x] Experiment: a mark at the foot of each page that goes on: kept, as a rule naming the next
  page ([ui/](../ui/README.md#states)).
- [x] Experiment: after the end of text, dim the address past the characters the document used:
  dropped after trying it (#73). It shows only at the end of a text, most addresses use all their
  bits so nothing dims, and the characters dim all at once at the end. The decoder's `used` stays
  ([0065](../decisions/0065-used-bits-of-an-address.md)); `v1-rc2` was cut with it, and the site
  stays on `v1-rc1`.
- [ ] When it's built: delete what of `docs/ui/` the app now holds.

## To decide

## Notes

- What the UI spec hasn't designed yet is Phase 7's ([7-app-the-rest.md](7-app-the-rest.md)).
