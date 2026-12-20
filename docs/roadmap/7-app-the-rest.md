# Phase 7: app, the rest

## Why

What Phase 5 left undesigned: each a short design round, in the app itself, then build. None of it touches an address, so it comes after the freeze.

## Tasks

- [x] An options menu, in place of the bands (dropped: clutter, no value yet; the room beside the
  monitor stays): phosphor, font and effects, the root's `data-phos`, `data-font` and `data-fx`,
  kept in the browser; the self-test, now reached only from it. `F5` on desktop, `≡` on phones,
  where help moves into it. An about line under the monitor, in options on phones.
- [ ] Swipe to turn pages on phones; focus order and screen-reader labels.
- [ ] The help and self-test panels take another layout on small screens, where they overflow,
  rather than scroll. The self-test on phones is settled: the size of options and help.
- [x] Bundle the other fonts, Share Tech Mono and IBM Plex Mono, as VT323 is
  ([0061](../decisions/0061-fonts-bundled-from-fontsource.md)).
