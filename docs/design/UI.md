# The Likely Library: UI reference

The design the real app should follow. The rules are written down here; the code to reuse is next to it.

| File             | What it is                                                                                                        | Reuse in the app?             |
| ---------------- | ----------------------------------------------------------------------------------------------------------------- | ----------------------------- |
| `crt.css`        | Every colour, font, effect, layout mode and screen part                                                           | Yes, link it as is            |
| `crt-layout.js`  | Picks the layout mode; sizes the address field                                                                    | Yes, import it                |
| `reference.html` | Every state the app draws, with fake data, and a ⚙ panel for the settings                                         | No, it's the picture to match |
| `devices.html`   | Shows a page at phone and tablet sizes in iframes                                                                 | No, a checking tool           |
| `snap.sh`        | Regenerates `snaps/` with headless Edge or Chrome (`snaps/` isn't in git: run it to get the pictures named below) | No, a checking tool           |

Run the static server in the repo root (`python -m http.server 8765 --bind 127.0.0.1`) and open
`http://localhost:8765/docs/design/reference.html`. The hash selects what's shown:
`#state=page&phos=amber&font=vt&fx=glow,scan,curve,surprisal`, plus `&clean` to hide the ⚙ panel
and `&sheet` to open the mobile sheet. Round 1 of the exploration (three layouts, the first layout
mock) is at git tag `design-round-1`.

## The idea

libraryofbabel.info is the pure elegance of mathematics. This library is its "high tech", but still
retro, counterpart: a phosphor CRT terminal in the style of an 80s library catalogue terminal. One
glowing colour on black, a monospace font, and a fixed set of function keys. The reader never has to
type a command.

**Wording.** It's a library: every text is already on the shelves. So the screen never says a page
is being written or generated; it's _retrieved_ (`RETRIEVING PAGE 2`, `GETTING PAGE 2` where space is
short).

## Settings (changeable)

All on the root element, `<body class="crt">`. The app should keep them changeable; how the reader
changes them (a settings screen, F-key) is not designed yet.

| Attribute   | Values                                                          | Default                     |
| ----------- | --------------------------------------------------------------- | --------------------------- |
| `data-phos` | `amber` (P3), `green` (P1), `white` (P4), `cyan`                | `amber`                     |
| `data-font` | `vt` (VT323), `share` (Share Tech Mono), `plex` (IBM Plex Mono) | `vt`                        |
| `data-fx`   | any of `glow scan curve flicker surprisal`, space-separated     | `glow scan curve surprisal` |

- Each phosphor sets four colours: `--fg` (text), `--dim` (labels, rules), `--bg` (screen), `--glow`.
- Each font sets `--font-scale` (font size ÷ row height). The values are tuned so all three fonts fit
  about the same number of columns.
- `flicker` and the cursor blink stop under `prefers-reduced-motion`.
- The fonts come from Google Fonts in the mock. The app should bundle them.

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
    finding. FIND also toggles (pressing it again leaves find), as F4 does on desktop. Help and
    self-test panels close when tapped.
  - The header drops the edition and the clock and shows a `≡` key. It opens the bands as a sheet.
  - Longer labels are shortened (`TOKENS` to `TOK`; the address length goes).

All the numbers are CSS variables at the top of `crt.css`.

## The screen

A grid of 26 rows that always fills the screen height, so the screen shows the same text at every
size, only bigger or smaller. Document text is at most 84 columns wide. Top to bottom:

1. **Header (1 row).** `THE LIKELY LIBRARY` in inverse video, the edition, a clock.
2. **Address box.** The address after a fixed `0.` (kept on purpose: an address is a point in
   [0, 1)). It wraps onto up to 3 lines and scrolls inside the box after that. It's editable: typing
   or pasting an address and pressing F2 opens it. It's a textarea that sizes to its text
   (`field-sizing: content`, or `autoSize()` from `crt-layout.js` where that isn't supported).
   **While finding, the find box takes its place:** `FIND A TEXT`, a `>` prompt, the text (also up
   to 3 lines, wrapping at words; class `prose`). ENTER finds; F2 opens the found address. F4 (FIND)
   toggles: pressing it again goes back to the address box, as does ESC.
3. **Document.** The page text. It scrolls if it doesn't fit (dense pages, or a 3-line address).
4. **Status line (1 row).** What's going on and the numbers that matter.
5. **Function keys (1 row).** `F1 HELP  F2 OPEN  F3 RANDOM  F4 FIND  ← PREV  → NEXT  ESC STOP`.
   They're buttons as well as keys. A key that does nothing in the current state is dimmed; the key
   that's in progress blinks.
   **Hover and keyboard focus invert the whole key:** `F3 RANDOM` becomes one inverse-video block
   with a glow (`snaps/key-hover.png`). On a touch bar with a mouse, the button inverts the same way.
   (Tried and dropped: outlining the cap; a "swap" where the cap went dark inside the lit key.)

With a 3-line address the document gets about 15 rows. That fits most 256-token pages; denser ones
scroll.

### Surprisal shading

A token's brightness follows how many bits it cost: `opacity = 0.4 + 0.6 × s`, with
`s = min(1, bits / 14)` set per token as `--s`. Predictable words are dim and surprising ones glow,
which shows the library's idea right on the page. The decoder already knows every token's
probability, so this costs nothing. The 14-bit ceiling is a guess to tune on real documents.

## States

Each one is in `reference.html#state=<name>`, and in `snaps/state-<name>.png`.

| State        | Document area                                                                                         | Status line                                                     | Keys                                  |
| ------------ | ----------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | ------------------------------------- |
| `home`       | What the library is, and what F2 / F3 / F4 do                                                         | `NO DOCUMENT OPEN`                                              | PREV, NEXT, STOP off                  |
| `loading`    | **Full screen** (boot screen): model, edition and weights hash, engine, coder, download meter, cursor | (none)                                                          | (none)                                |
| `retrieving` | The page as it arrives, block cursor at the end                                                       | `RETRIEVING PAGE n` (`GETTING` on phones), meter, tokens, tok/s | STOP blinks; PREV, NEXT off           |
| `page`       | The page                                                                                              | Page n/m, tokens, bits, address length                          | PREV off on page 1                    |
| `stopped`    | The part retrieved, then `── STOPPED · → TO CARRY ON ──`                                              | Where it stopped                                                | NEXT carries on                       |
| `end`        | Last page, `── END OF TEXT ──`, the shortest address as a link                                        | Page n/n · END, shortest length                                 | NEXT off                              |
| `limit`      | Last page, `── TOKEN LIMIT ──` and why it stops                                                       | Page 16/16 · LIMIT                                              | NEXT off                              |
| `find`       | Find box in the address box's place; the text, and its address as a link                              | Found, tokens, bits, length                                     | FIND lit; FIND again or ESC goes back |
| `help`       | Panel over the page: one-paragraph idea, the keys                                                     | (unchanged)                                                     | HELP lit; ESC (or a tap) closes       |
| `selftest`   | Panel: pass/fail, address, bits, fingerprint, edition                                                 | (unchanged)                                                     |                                       |
| `error`      | **Full screen** (boot screen): what failed, the raw error, what to do                                 | (none)                                                          | (none)                                |

How self-test is reached isn't designed yet (a key in help, or a link in the edition band).

**Boot screen.** While the model loads, or if it fails to, the boot screen replaces the whole UI:
header, address, status line and keys are gone, and the bands are hidden (they keep their space, so
nothing jumps when the UI appears). Set `.crt-boot` on the root; the boot screen is the
`.crt-boot-screen` element at the top of `.crt-tty`. It reads like a terminal starting up: the
title, the edition's parts, a meter, a blinking cursor. Errors here are load errors; errors after
loading (a failed decode) would show in the normal UI, which isn't designed yet.

## Not designed yet

- What's in the bands: the instrument panel (bits per token as it arrives), document stats, the full
  address on a paper tape, the about / edition / how-it-works text.
- How the reader changes the settings.
- Page turning by swiping on phones.
- Focus order and screen-reader labels (the keys are real buttons; the rest is untested).
