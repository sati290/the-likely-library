// Scrolling a whole row at a time, with the TUI scrollbar, ported from docs/ui/crt-scroll.js; the
// rules are in docs/ui/README.md#scrolling, the look in ./crt.css's .crt-sb.

/** What a wheel click sends: 100 pixels in Chromium and WebKit, 3 lines in Firefox. */
const CLICK = { px: 100, lines: 3 };
/** A held arrow or track: the wait before it repeats, and between repeats, in ms. */
const REPEAT = { after: 800, every: 150 };

/** The track's lit block, in rows from the track's top, for `shown` rows of `total` scrolled
 * `fraction` (0 to 1) of the way down; the track is the rows between the arrows. */
export function block(shown: number, total: number, fraction: number): { at: number; size: number; rows: number } {
  const rows = shown - 2;
  const size = Math.min(rows, Math.max(1, Math.round((rows * shown) / total)));
  return { at: Math.round(fraction * (rows - size)), size, rows };
}

/** A wheel event's movement in wheel clicks, a screen being `screen` rows (`deltaMode` 2). */
export function clicks(deltaY: number, deltaMode: number, screen: number): number {
  return deltaMode === 1 ? deltaY / CLICK.lines : deltaMode === 2 ? deltaY * screen : deltaY / CLICK.px;
}

/** The rows a key scrolls the document, a screen being `screen` rows, or undefined if it doesn't. */
export function rowsFor(key: string, screen: number): number | undefined {
  switch (key) {
    case "ArrowUp":
      return -1;
    case "ArrowDown":
      return 1;
    case "PageUp":
      return -screen;
    case "PageDown":
    case " ":
      return screen;
    case "Home":
      return -Infinity;
    case "End":
      return Infinity;
  }
}

export type Scrollbar = {
  /** Draws the bar again: after the scroller's content changed in a way it can't see (a box's value). */
  update(): void;
  /** Scrolls `rows` rows, down if positive; ±Infinity goes to an end. */
  by(rows: number): void;
  /** A screen's rows: all shown but one, kept for context. */
  screen(): number;
};

/** Scrolls `el` a whole row at a time, drawing its bar in the empty `bar`; a held arrow or track
 * repeats if `repeat` (the document's does, a box's doesn't). */
export function scrollbar(el: HTMLElement, bar: HTMLElement, repeat: boolean): Scrollbar {
  bar.innerHTML = '<b class="up"></b><i><i></i></i><b class="dn"></b>';
  const [up, track, dn] = bar.children as unknown as [HTMLElement, HTMLElement, HTMLElement];
  const thumb = track.firstElementChild as HTMLElement;
  const row = () => parseFloat(getComputedStyle(el).lineHeight);
  const max = () => el.scrollHeight - el.clientHeight;
  const to = (top: number) => {
    el.scrollTop = Math.max(0, Math.min(max(), Math.round(top / row()) * row()));
  };
  const by = (rows: number) => to(el.scrollTop + rows * row());
  const screen = () => Math.max(1, Math.round(el.clientHeight / row()) - 1);

  const update = () => {
    const r = row();
    const shown = Math.round(el.clientHeight / r);
    const total = Math.ceil(el.scrollHeight / r);
    bar.hidden = total <= shown;
    bar.style.height = `${shown * r}px`;
    bar.classList.toggle("short", shown < 3);
    up.classList.toggle("off", el.scrollTop <= 0);
    dn.classList.toggle("off", el.scrollTop >= max() - 1);
    // A box scrolled past its first line, which holds its `0.` or `>`.
    bar.parentElement?.classList.toggle("scrolled", el.scrollTop > 0);
    if (bar.hidden || shown < 3) return;
    const { at, size, rows } = block(shown, total, el.scrollTop / max());
    thumb.style.top = `${(at / rows) * 100}%`;
    thumb.style.height = `${(size / rows) * 100}%`;
  };

  // Wheel and trackpad: a wheel click scrolls a row; a trackpad's small movements add up until
  // they make one.
  let wheel = 0;
  el.addEventListener(
    "wheel",
    (e) => {
      if (max() <= 0) return;
      e.preventDefault();
      wheel += clicks(e.deltaY, e.deltaMode, screen());
      const rows = Math.trunc(wheel);
      wheel -= rows;
      if (rows) by(rows);
    },
    { passive: false },
  );

  // Touch: a drag moves the text in row steps, with no momentum.
  let touch: { y: number; top: number } | undefined;
  el.addEventListener("touchstart", (e) => void (touch = { y: e.touches[0].clientY, top: el.scrollTop }), { passive: true });
  el.addEventListener(
    "touchmove",
    (e) => {
      if (!touch || max() <= 0) return;
      e.preventDefault();
      to(touch.top + touch.y - e.touches[0].clientY);
    },
    { passive: false },
  );

  // The bar: an arrow moves a row, a click on the track a screen (held, both repeat if `repeat`);
  // the lit block can be dragged.
  bar.addEventListener("pointerdown", (e) => {
    // Keeps the focus where it was: a box being typed in stays so.
    e.preventDefault();
    if (e.target === thumb) {
      const [y, top, per] = [e.clientY, el.scrollTop, el.scrollHeight / track.clientHeight];
      const move = (m: PointerEvent) => to(top + (m.clientY - y) * per);
      bar.setPointerCapture(e.pointerId);
      bar.addEventListener("pointermove", move);
      bar.addEventListener("pointerup", () => bar.removeEventListener("pointermove", move), { once: true });
      return;
    }
    const down = e.clientY > thumb.getBoundingClientRect().top;
    const step = e.target === up ? () => by(-1) : e.target === dn ? () => by(1) : () => by((down ? 1 : -1) * screen());
    step();
    if (!repeat) return;
    let timer = setTimeout(function again() {
      step();
      timer = setTimeout(again, REPEAT.every);
    }, REPEAT.after);
    const held = new AbortController();
    const stop = () => {
      clearTimeout(timer);
      held.abort();
    };
    addEventListener("pointerup", stop, { signal: held.signal });
    addEventListener("pointercancel", stop, { signal: held.signal });
  });

  // A box's bar is in its label, whose click would focus the box, and scroll it to the caret.
  bar.addEventListener("click", (e) => e.preventDefault());

  el.addEventListener("scroll", update);
  el.addEventListener("input", update);
  addEventListener("resize", update);
  // Shown after being hidden, or the layout changing: the scroller's size changes.
  new ResizeObserver(update).observe(el);
  // A page arriving, or another page shown.
  new MutationObserver(update).observe(el, { childList: true, subtree: true, characterData: true });
  void document.fonts.ready.then(update);
  update();
  return { update, by, screen };
}
