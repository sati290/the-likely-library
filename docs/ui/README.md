# The Likely Library: UI reference

The design the real app should follow. The rules are written down here; the code to reuse is next to it.

| File | What it is | Reuse in the app? |
|---|---|---|
| `crt.css` | Every colour, font, effect, layout mode and screen part | Yes, link it as is |
| `crt-layout.js` | Picks the layout mode; sizes the address field | Yes, import it |
| `crt-scroll.js` | Scrolls a whole row at a time; draws the scrollbar | Yes, port it to TS |
| `reference.html` | Every state the app draws, with fake data, and a ⚙ panel for the settings | No, it's the picture to match |
| `devices.html` | Shows a page at phone and tablet sizes in iframes | No, a checking tool |
| `snap.sh` | Regenerates `snaps/` with headless Edge or Chrome (`snaps/` isn't in git: run it to get the pictures named below) | No, a checking tool |

Run the static server in the repo root (`python -m http.server 8765 --bind 127.0.0.1`) and open
`http://localhost:8765/docs/ui/reference.html`. The hash selects what's shown:
`#state=page&phos=amber&font=vt&fx=glow,scan,curve,surprisal`, plus `&clean` to hide the ⚙ panel
and `&sheet` to open the mobile sheet. Round 1 of the exploration (three layouts, the first layout
mock) is at git tag `design-round-1`.

## The idea

libraryofbabel.info is the pure elegance of mathematics. This library is its "high tech", but still
retro, counterpart: a phosphor CRT terminal in the style of an 80s library catalogue terminal. One
glowing colour on black, a monospace font, and a fixed set of function keys. The reader never has to
type a command.

**Wording.** It's a library: every text is already on the shelves. So the screen never says a page
is being written or generated; it's *retrieved* (`RETRIEVING PAGE 2`, `GETTING PAGE 2` where space is
short).

## Settings (changeable)

All on the root element, `<body class="crt">`. The app should keep them changeable; how the reader
changes them (a settings screen, F-key) is not designed yet.

| Attribute | Values | Default |
|---|---|---|
| `data-phos` | `amber` (P3), `green` (P1), `white` (P4), `cyan` | `amber` |
| `data-font` | `vt` (VT323), `share` (Share Tech Mono), `plex` (IBM Plex Mono) | `vt` |
| `data-fx` | any of `glow scan curve flicker surprisal`, space-separated | `glow scan curve surprisal` |

- Each phosphor sets four colours: `--fg` (text), `--dim` (labels, rules), `--bg` (screen), `--glow`.
- Each font sets `--font-scale` (font size ÷ row height). The values are tuned so all three fonts fit
  about the same number of columns.
- `flicker` and the cursor blink stop under `prefers-reduced-motion`.
- The fonts come from Google Fonts in the mock. The app bundles them
  ([0061](../decisions/0061-fonts-bundled-from-fontsource.md)).

## Page layout

`crt-layout.js` puts one of three modes on the root:

- **Desktop.** The monitor is 4:3 and fits the window height (32px above and below), with an 18px
  casing. It stops growing at 1400px wide. The bands to its left and right hold the placeholders:
  about / edition / how it works on the left; instrument panel / document stats / paper tape on the
  right.
- **Stacked (`.crt-stacked`).** If a band would be narrower than 220px, both bands move under the
  monitor. Small laptops and tablets end up here.
- **Mobile (`.crt-mobile`).** If a screen row would be shorter than 17px (about a 15px font), the
  4:3 shape gives way: the screen fills the viewport and rows are a fixed 24px (about 38 columns in
  VT323). Phones end up here, held either way.
  - The function keys become a touch bar: `◀ RANDOM FIND OPEN ▶`, at least 46px tall. The second
    slot follows the context: RANDOM normally, STOP while a page is being retrieved, BACK while
    finding. FIND also toggles (pressing it again leaves find), as F4 does on desktop, and is lit in
    inverse video while find is on. Help and self-test panels close when tapped.
  - The header drops the edition and the clock and shows a `≡` key. It opens the bands as a sheet
    (Status: planned, [7-app-the-rest.md](../roadmap/7-app-the-rest.md)). Until the bands have
    content, the app's `≡` opens help instead, which is how a phone reaches the self-test.
  - Longer labels are shortened (`TOKENS` to `TOK`; the address length goes).

All the numbers are CSS variables at the top of `crt.css`.

## The screen

A grid of 26 rows that always fills the screen height, so the screen shows the same text at every
size, only bigger or smaller. Document text is at most 84 columns wide. Top to bottom:

1. **Header (1 row).** `THE LIKELY LIBRARY` in inverse video, the edition in the middle, a clock.
2. **Address box.** The address after a fixed `0.` (kept on purpose: an address is a point in
   [0, 1)). It wraps onto up to 2 lines and [scrolls](#scrolling) inside the box after that. It's editable: typing
   or pasting an address and pressing F2 opens it. It takes only address characters (`0-9a-v`,
   lowercased; a leading `0.`, typed or pasted, goes), so any keys typed make an address. It's a textarea that sizes to its text
   (`field-sizing: content`, or `autoSize()` from `crt-layout.js` where that isn't supported).
   **While finding, the find box takes its place:** `FIND A TEXT`, a `>` prompt, the text (up to 5 lines,
   wrapping at words; class `prose`: in find, the document area holds only the result). ENTER or F2 finds, F2 (and OPEN on
   phones) labelled `GO` until then; once found, it's OPEN again and opens the found address, and
   changing the text clears the result, so F2 goes again. F4 (FIND)
   toggles: pressing it again goes back to the address box, as does ESC.
3. **Document.** The page text. It [scrolls](#scrolling) if it doesn't fit (dense pages, or a 2-line address).
4. **Status line (1 row).** What's going on and the numbers that matter.
5. **Function keys (1 row).** `F1 HELP  F2 OPEN  F3 RANDOM  F4 FIND  ← PREV  → NEXT  ESC STOP`.
   They're buttons as well as keys. A key that does nothing in the current state is dimmed; the key
   that's in progress blinks.
   **Hover and keyboard focus invert the whole key:** `F3 RANDOM` becomes one inverse-video block
   with a glow (`snaps/key-hover.png`). On a touch bar with a mouse, the button inverts the same way.
   (Tried and dropped: outlining the cap; a "swap" where the cap went dark inside the lit key.)

With a 2-line address the document gets about 16 rows. That fits most 256-token pages; denser ones
scroll.

### Scrolling

What doesn't fit (a dense page, an address past 2 lines) scrolls a whole row at a time, never
smoothly: a wheel click scrolls one row (a trackpad's movement adds up into rows), a touch drag
moves in row steps with no momentum, and out of the boxes ↑ ↓ move the document a row, PgUp, PgDn
and Space a screen, Home and End to its ends. The document area shows whole rows only, so no line is
cut in half. The scrollbar (`.crt-sb`) is a TUI one, one column wide and in whole rows: a ▲, the
track (a thin dim line) and a ▼. The track's lit block is what's shown; an arrow that can't go
further dims. A box's takes the box's last column and, at 2 rows, has only the arrows; scrolled past
its first line, the box's `0.` or `>` goes, its room kept; the document's sits right under it, in a
column kept free so text never reflows when it appears. An arrow moves a row, a click on the track a
screen; held, the document's repeat after 800 ms, every 150 ms, a box's don't; the lit block can be
dragged (`reference.html#state=dense`, `snaps/state-dense.png`;
[0063](../decisions/0063-scroll-by-rows-with-a-tui-scrollbar.md)).

### Surprisal shading

A token's brightness follows how many bits it cost: `opacity = 0.5 + 0.5 × s`, with
`s = min(1, bits / 14)` set per token as `--s`. Predictable words are dim and surprising ones glow,
which shows the library's idea right on the page. The decoder already knows every token's
probability, so this costs nothing. The 14-bit ceiling is about the 95th percentile of per-token
bits in random documents (median about 5), so only outliers glow fully.

## States

Each one is in `reference.html#state=<name>`, and in `snaps/state-<name>.png`.

| State | Document area | Status line | Keys |
|---|---|---|---|
| `home` | What the library is, and what F2 / F3 / F4 do; above it, after a link for another edition, the [warning](#states) | `NO DOCUMENT OPEN` | PREV, NEXT, STOP off |
| `loading` | **Full screen** (boot screen): model, edition and weights hash, engine, coder, download meter, cursor | (none) | (none) |
| `retrieving` | The page as it arrives, block cursor at the end | `RETRIEVING PAGE n` (`GETTING` on phones), meter, tokens, tok/s; first `CATCHING UP` and its meter while a new decoder decodes the tokens before the page again (after the self-test, or a retry) | STOP blinks; PREV, NEXT off |
| `page` | The page, then `── → PAGE n+1 ──` (not a link: NEXT goes there; tried and dropped: a dim `...`, too like the text, and a `▼` after the last word) | Page n/m (n/? until the text ends; still n/? at the token limit), tokens, bits, address length | PREV off on page 1 |
| `stopped` | The part retrieved, then `── STOPPED · → TO CARRY ON ──` | Where it stopped | NEXT carries on |
| `end` | Last page, `── END OF TEXT ──`, the shortest address as a link; the address box's characters past those the document used dim, until edited ([0065](../decisions/0065-used-bits-of-an-address.md)) | Page n/n · END, shortest length | NEXT off |
| `limit` | Last page, `── TOKEN LIMIT ──` and why it stops | Page 16/? · LIMIT | NEXT off |
| `find` | Find box in the address box's place; the text's address as a link (the text is in the box) | Found, tokens, length | FIND lit; FIND again or ESC goes back |
| `help` | Panel over the page: one-paragraph idea, the keys, `T SELF-TEST` | (unchanged) | HELP lit; ESC, F1 (or a tap) closes; T runs the self-test |
| `selftest` | Panel: pass/fail for round trip and shortest address, address, bits, fingerprint, edition, the commit built (6 characters, and its branch unless it's main) | `SELF-TEST` | ESC (or a tap) closes |
| `failed` | Popup over any state above, as it was: `ERROR` on its border, `COULD NOT <action>`, `DETAIL` and the error's name, RETRY; once pressed, `RESTARTING` and a meter (`#state=restarting`) | `ERROR` | all off; ENTER or RETRY retries, nothing dismisses it |
| `error` | **Full screen** (boot screen): what failed, the raw error, what to do | (none) | (none) |

The self-test is reached from help: `T`, or its line there, which is a button.

**Boot screen.** While the model loads, or if it fails to, the boot screen replaces the whole UI:
header, address, status line and keys are gone, and the bands are hidden (they keep their space, so
nothing jumps when the UI appears). Set `.crt-boot` on the root; the boot screen is the
`.crt-boot-screen` element at the top of `.crt-tty`. It reads like a terminal starting up: the
title, the edition's parts, a meter, a blinking cursor. Errors here are load errors, a retry's load
included, whose retry then does again what failed. Errors the engine survives (a malformed
address, a text find can't take) take the status line, in inverse video.

**Edition warning.** A link for another edition, or naming none, goes home and opens nothing
([0058](../decisions/0058-url-fragment-edition-address.md)). Home then starts with an inverse
`WARNING` and why, wrapping, never cut: `THAT LINK IS FOR EDITION V0. THIS SITE HAS V1, WHERE ITS
ADDRESS IS ANOTHER DOCUMENT.` (or `THAT LINK NAMES NO EDITION. THIS SITE HAS V1.`). It stays through
help, find and the self-test, until a document opens or another link is followed (`#state=warning`).

**Error popup (`failed`).** When the engine stops after the load, a small panel (`.crt-panel.crt-alert`)
goes in the middle of the screen, over the state shown, which stays: `ERROR` on its border, `COULD NOT RETRIEVE PAGE 3` (or
`OPEN THE ADDRESS`, `OPEN A RANDOM ADDRESS`, `FIND THE TEXT`, `RUN THE SELF-TEST`), `DETAIL` and the error's
name in the screen's voice (`ENGINE PANIC`, `STACK OVERFLOW`, `MEMORY FAULT`, `ENGINE FAULT`,
`COMMUNICATION ERROR`, `PROTOCOL ERROR`, `MEMORY ERROR`; the raw error goes to the console) and RETRY. Retry
restarts the engine, RETRY giving way to `RESTARTING` and the load's meter, the popup staying up;
then it closes and the action shows its progress as if it hadn't failed
([0064](../decisions/0064-error-popup-after-the-load.md)).

## Not designed yet

- What's in the bands: the instrument panel (bits per token as it arrives), document stats, the full
  address on a paper tape, the about / edition / how-it-works text.
- How the reader changes the settings.
- Page turning by swiping on phones.
- The help and self-test panels on small screens, where they overflow.
- Focus order and screen-reader labels (the keys are real buttons; the rest is untested).
