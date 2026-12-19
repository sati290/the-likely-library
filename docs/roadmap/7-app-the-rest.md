# Phase 7: app, the rest

## Why

What Phase 5 left undesigned: each a short design round, in the app itself, then build. None of it touches an address, so it comes after the freeze.

## Tasks

- [ ] Bands, empty for now: about, edition and how it works on the left; an instrument panel
  (bits per token as they arrive), document stats and the full address on a paper tape on the
  right. Stacked layouts put them under the monitor; on phones, `≡` opens them as a sheet, and
  help moves there (it's `≡`'s for now).
- [ ] Settings screen and where self-test lives: the root's `data-phos`, `data-font` and `data-fx`,
  which `crt.css` already draws.
- [ ] Swipe to turn pages on phones; focus order and screen-reader labels.
- [ ] The help and self-test panels take another layout on small screens, where they overflow,
  rather than scroll.
- [ ] Bundle the other fonts, Share Tech Mono and IBM Plex Mono, as VT323 is
  ([0061](../decisions/0061-fonts-bundled-from-fontsource.md)).

## To decide

- Each band's content and layout, in its design round.
- How the reader reaches the settings, and whether self-test sits there or stays a state of its own.
