# Phase 7: app, the rest

## Why

What the UI spec lists as [not designed yet](../ui/README.md#not-designed-yet): each a short design
round, then build. None of it touches an address, so it comes after the freeze.

## Tasks

- [ ] Bands: live bits-per-token instrument, document stats, the address on paper tape, about text;
  on phones, `≡` opens them as a sheet ([ui/](../ui/README.md#page-layout)), and help moves there
  (it's `≡`'s for now).
- [ ] Settings screen (phosphor, font, effects) and where self-test lives.
- [ ] Swipe to turn pages on phones; focus order and screen-reader labels.
- [ ] The help and self-test panels take another layout on small screens, where they overflow,
  rather than scroll.
- [ ] Bundle the other fonts, Share Tech Mono and IBM Plex Mono, as VT323 is
  ([0061](../decisions/0061-fonts-bundled-from-fontsource.md)).

## To decide

- Each band's content and layout, in its design round.
- How the reader reaches the settings, and whether self-test sits there or stays a state of its own.
