# 0063. What doesn't fit scrolls by whole rows, with a TUI scrollbar

Status: accepted (2026-12-12) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** a page that doesn't fit the document area, and an address or find text past its box's
2 lines, scroll a whole row at a time (a wheel click, an arrow, a key), with a scrollbar drawn as
a TUI one: one column wide, a ▲, a track with a lit block and a ▼, in whole rows. The look and the
rules are in `app/src/scroll.ts`, `app/src/keys.ts` and `app/src/crt.css`.

**Why:**
- A 256-token page can't always fit: a phone's screen holds about 38 columns by 25 rows, roughly
  950 characters, and a dense page is more.
- A bar shows there's more, which a hidden scrollbar didn't; a TUI's bar fits the terminal look,
  and whole rows keep the screen a grid of characters, never a line cut in half.

**Rejected:**
- **Making a page always fit:** smaller type on dense pages breaks "the same text at every size",
  and a page size per layout would change what a page is.
- **The browser's own scrollbar, styled:** its shape can't be a column of characters.
- **A thin rail in the screen's margin, and hollow boxed arrows:** tried in the mock; the first
  doesn't read as a terminal's, and a VT323 column (about 9px) is too narrow for boxes around the
  arrows.
- **Smooth scrolling, or 3 rows a wheel click:** one row a click keeps the reader's place, and
  suits the 2-row boxes too.
