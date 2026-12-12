// The Likely Library: scrolling a whole row at a time, with the TUI scrollbar. Pair with crt.css's
// .crt-sb; rules in docs/ui/README.md#scrolling.
//
// Usage: import { scrollbar } from './crt-scroll.js'; const update = scrollbar(scroller, bar, repeat);
// `bar` is an empty element; `repeat` says whether a held arrow or track repeats (the document's
// does, a box's doesn't); call `update()` after changing the scroller's content. While scrolled
// from its top, the scroller has the class `scrolled`.

/** What a wheel click sends: 100 pixels in Chromium and WebKit, 3 lines in Firefox. */
const CLICK = { px: 100, lines: 3 };
/** A held arrow or track: the wait before it repeats, and between repeats, in ms. */
const REPEAT = { after: 800, every: 150 };

export function scrollbar(el, bar, repeat = true) {
  bar.innerHTML = '<b class="up"></b><i><i></i></i><b class="dn"></b>';
  const [up, track, dn] = bar.children, thumb = track.firstChild;
  const row = () => parseFloat(getComputedStyle(el).lineHeight);
  const screen = (r) => Math.max(1, Math.round(el.clientHeight / r) - 1);
  const by = (rows) => {
    const r = row(), top = Math.round((el.scrollTop + rows * r) / r) * r;
    el.scrollTop = Math.max(0, Math.min(el.scrollHeight - el.clientHeight, top));
  };

  // Layout read first, then written.
  const update = () => {
    const [r, top, height, client] = [row(), el.scrollTop, el.scrollHeight, el.clientHeight];
    const shown = Math.round(client / r), total = Math.ceil(height / r), max = height - client;
    bar.hidden = max <= 0;
    bar.style.height = `${shown * r}px`;
    bar.classList.toggle('short', shown < 3);
    up.classList.toggle('off', top <= 0);
    dn.classList.toggle('off', top >= max - 1);
    el.classList.toggle('scrolled', top > 0);
    if (bar.hidden || shown < 3) return;
    // The track holds the rows between the arrows; its lit block, in whole rows, is what's shown.
    const rows = shown - 2, size = Math.min(rows, Math.max(1, Math.round((rows * shown) / total)));
    const at = Math.round((top / max) * (rows - size));
    thumb.style.top = `${(at / rows) * 100}%`;
    thumb.style.height = `${(size / rows) * 100}%`;
  };

  // Wheel and trackpad: a wheel click scrolls a row; a trackpad's small movements add up until they
  // make one.
  let wheel = 0;
  el.addEventListener('wheel', (e) => {
    if (el.scrollHeight <= el.clientHeight) return;
    e.preventDefault();
    wheel += e.deltaMode === 1 ? e.deltaY / CLICK.lines : e.deltaMode === 2 ? e.deltaY * screen(row()) : e.deltaY / CLICK.px;
    const rows = Math.trunc(wheel);
    wheel -= rows;
    if (rows) by(rows);
  }, { passive: false });

  // Touch: a drag moves the text in row steps, with no momentum.
  let touch;
  el.addEventListener('touchstart', (e) => { touch = { y: e.touches[0].clientY, top: el.scrollTop }; }, { passive: true });
  el.addEventListener('touchmove', (e) => {
    if (!touch || el.scrollHeight <= el.clientHeight) return;
    e.preventDefault();
    by((touch.top + touch.y - e.touches[0].clientY - el.scrollTop) / row());
  }, { passive: false });

  // The bar: an arrow moves a row, a click on the track a screen (held, both repeat if `repeat`);
  // the lit block can be dragged. Pointer up or cancelled, the press ends.
  bar.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    const press = new AbortController(), end = { signal: press.signal };
    if (e.target === thumb) {
      const y = e.clientY, top = el.scrollTop, per = el.scrollHeight / track.clientHeight;
      bar.setPointerCapture(e.pointerId);
      bar.addEventListener('pointermove', (m) => by((top + (m.clientY - y) * per - el.scrollTop) / row()), end);
    } else {
      const arrow = e.target === up || e.target === dn;
      const dir = e.target === up ? -1 : e.target === dn ? 1 : e.clientY > thumb.getBoundingClientRect().top ? 1 : -1;
      const step = () => by(dir * (arrow ? 1 : screen(row())));
      step();
      if (repeat) {
        let timer = setTimeout(function again() { step(); timer = setTimeout(again, REPEAT.every); }, REPEAT.after);
        press.signal.addEventListener('abort', () => clearTimeout(timer));
      }
    }
    addEventListener('pointerup', () => press.abort(), end);
    addEventListener('pointercancel', () => press.abort(), end);
  });
  // Nothing in the bar does more than that: a box's bar is in its label, whose click would focus
  // the box, and scroll it to the caret.
  bar.addEventListener('click', (e) => e.preventDefault());

  el.addEventListener('scroll', update);
  el.addEventListener('input', update);
  new ResizeObserver(update).observe(el);
  update();
  return update;
}
