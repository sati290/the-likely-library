// Scrolling a whole row at a time, with the TUI scrollbar, ported from docs/ui/crt-scroll.js; why:
// docs/decisions/0063-scroll-by-rows-with-a-tui-scrollbar.md. The look is ./crt.css's .crt-sb; the
// keys that scroll are ./keys.ts's.
import type { Scroll } from "./keys";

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

/** Scrolls `el` a whole row at a time, drawing its bar in the empty `bar`; a held arrow or track
 * repeats if `repeat` (the document's does, a box's doesn't). While scrolled from its top, `el` has
 * the class `scrolled`. Returns the scroll by a row, a screen or to an end. */
export function scrollbar(el: HTMLElement, bar: HTMLElement, repeat: boolean): (step: Scroll) => void {
  bar.innerHTML = '<b class="up"></b><i><i></i></i><b class="dn"></b>';
  const [up, track, dn] = bar.children as unknown as [HTMLElement, HTMLElement, HTMLElement];
  const thumb = track.firstElementChild as HTMLElement;
  const row = () => parseFloat(getComputedStyle(el).lineHeight);
  /** A screen's rows: all shown but one, kept for context. */
  const screen = (r: number) => Math.max(1, Math.round(el.clientHeight / r) - 1);
  const by = (rows: number) => {
    const r = row();
    const top = Math.round((el.scrollTop + rows * r) / r) * r;
    el.scrollTop = Math.max(0, Math.min(el.scrollHeight - el.clientHeight, top));
  };
  const scroll = ({ by: unit, dir }: Scroll) => by(dir * (unit === "row" ? 1 : unit === "screen" ? screen(row()) : Infinity));

  // Layout read first, then written; at most once a frame, however many tokens arrive in one.
  const draw = () => {
    const [r, top, height, client] = [row(), el.scrollTop, el.scrollHeight, el.clientHeight];
    const shown = Math.round(client / r);
    const total = Math.ceil(height / r);
    const max = height - client;
    bar.hidden = max <= 0;
    bar.style.height = `${shown * r}px`;
    bar.classList.toggle("short", shown < 3);
    up.classList.toggle("off", top <= 0);
    dn.classList.toggle("off", top >= max - 1);
    el.classList.toggle("scrolled", top > 0);
    if (bar.hidden || shown < 3) return;
    const { at, size, rows } = block(shown, total, top / max);
    thumb.style.top = `${(at / rows) * 100}%`;
    thumb.style.height = `${(size / rows) * 100}%`;
  };
  let queued = false;
  const update = () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      draw();
    });
  };

  // Wheel and trackpad: a wheel click scrolls a row; a trackpad's small movements add up until
  // they make one. Ctrl+wheel (and a trackpad's pinch) zooms, and at an end the page scrolls on.
  let wheel = 0;
  el.addEventListener(
    "wheel",
    (e) => {
      // deltaMode first: Firefox gives lines only if it's read before deltaY.
      const mode = e.deltaMode;
      if (e.ctrlKey || !e.deltaY || el.scrollHeight <= el.clientHeight) return;
      const max = el.scrollHeight - el.clientHeight;
      if ((e.deltaY < 0 && el.scrollTop <= 0) || (e.deltaY > 0 && el.scrollTop >= max - 1)) return void (wheel = 0);
      e.preventDefault();
      wheel += clicks(e.deltaY, mode, screen(row()));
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
      // Two fingers pinch-zoom.
      if (!touch || e.touches.length > 1 || el.scrollHeight <= el.clientHeight) return;
      e.preventDefault();
      by((touch.top + touch.y - e.touches[0].clientY - el.scrollTop) / row());
    },
    { passive: false },
  );

  // The bar: an arrow moves a row, a click on the track a screen (held, both repeat if `repeat`);
  // the lit block can be dragged. Pointer up or cancelled, the press ends.
  bar.addEventListener("pointerdown", (e) => {
    // The main button only: another's release may never come (a context menu takes it).
    if (e.button !== 0) return;
    // Keeps the focus where it was: a box being typed in stays so.
    e.preventDefault();
    const press = new AbortController();
    const end = { signal: press.signal };
    // Captured, the release comes here even outside the window.
    bar.setPointerCapture(e.pointerId);
    if (e.target === thumb) {
      const [y, top, per] = [e.clientY, el.scrollTop, el.scrollHeight / track.clientHeight];
      bar.addEventListener("pointermove", (m) => by((top + (m.clientY - y) * per - el.scrollTop) / row()), end);
    } else {
      const arrow = e.target === up || e.target === dn;
      const dir = e.target === up ? -1 : e.target === dn ? 1 : e.clientY > thumb.getBoundingClientRect().top ? 1 : -1;
      const step = () => {
        // A held track stops where the lit block reaches the pointer.
        const lit = thumb.getBoundingClientRect();
        if (!arrow && (dir > 0 ? e.clientY < lit.bottom : e.clientY > lit.top)) return;
        scroll({ by: arrow ? "row" : "screen", dir });
      };
      step();
      if (repeat) {
        let timer = setTimeout(function again() {
          step();
          timer = setTimeout(again, REPEAT.every);
        }, REPEAT.after);
        press.signal.addEventListener("abort", () => clearTimeout(timer));
      }
    }
    addEventListener("pointerup", () => press.abort(), end);
    addEventListener("pointercancel", () => press.abort(), end);
    bar.addEventListener("lostpointercapture", () => press.abort(), end);
  });
  // Nothing in the bar does more than that: a box's bar is in its label, whose click would focus
  // the box, and scroll it to the caret.
  bar.addEventListener("click", (e) => e.preventDefault());

  el.addEventListener("scroll", update);
  // Typed, or set by the view, which then says so (view.ts's #value).
  el.addEventListener("input", update);
  // Shown after being hidden, or the layout changing: the scroller's size changes.
  new ResizeObserver(update).observe(el);
  // A page arriving, or another page shown.
  new MutationObserver(update).observe(el, { childList: true, subtree: true, characterData: true });
  void document.fonts.ready.then(update);
  update();
  return scroll;
}
