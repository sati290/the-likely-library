// The Likely Library: scrolling a whole row at a time, with the TUI scrollbar. Pair with crt.css's
// .crt-sb; rules in docs/ui/README.md#scrolling.
//
// Usage: import { scrollbar } from './crt-scroll.js'; const update = scrollbar(scroller, bar, repeat);
// `bar` is an empty element; `repeat` says whether a held arrow or track repeats (the document's
// does, a box's doesn't); call `update()` after changing the scroller's content.

/** What a wheel click sends: 100 pixels in Chromium and WebKit, 3 lines in Firefox. */
const CLICK = { px: 100, lines: 3 };
/** A held arrow or track: the wait before it repeats, and between repeats, in ms. */
const REPEAT = { after: 800, every: 150 };

export function scrollbar(el, bar, repeat = true) {
  bar.innerHTML = '<b class="up"></b><i><i></i></i><b class="dn"></b>';
  const [up, track, dn] = bar.children, thumb = track.firstChild;
  const row = () => parseFloat(getComputedStyle(el).lineHeight);
  const max = () => el.scrollHeight - el.clientHeight;
  const to = (top) => { el.scrollTop = Math.max(0, Math.min(max(), Math.round(top / row()) * row())); };
  const by = (rows) => to(el.scrollTop + rows * row());
  const screen = () => Math.max(1, Math.round(el.clientHeight / row()) - 1);

  const update = () => {
    const r = row(), shown = Math.round(el.clientHeight / r), total = Math.ceil(el.scrollHeight / r);
    bar.hidden = total <= shown;
    bar.style.height = `${shown * r}px`;
    bar.classList.toggle('short', shown < 3);
    up.classList.toggle('off', el.scrollTop <= 0);
    dn.classList.toggle('off', el.scrollTop >= max() - 1);
    // A box scrolled past its first line, which holds its `0.` or `>`.
    bar.parentElement.classList.toggle('scrolled', el.scrollTop > 0);
    if (bar.hidden || shown < 3) return;
    // The track holds the rows between the arrows; its filled part, in whole rows, is what's shown.
    const rows = shown - 2, size = Math.max(1, Math.round((rows * shown) / total));
    const at = Math.round((el.scrollTop / max()) * (rows - size));
    thumb.style.top = `${(at / rows) * 100}%`;
    thumb.style.height = `${(size / rows) * 100}%`;
  };

  // Wheel and trackpad: a wheel click scrolls a row; a trackpad's small movements add up until they
  // make one.
  let wheel = 0;
  el.addEventListener('wheel', (e) => {
    if (max() <= 0) return;
    e.preventDefault();
    wheel += e.deltaMode === 1 ? e.deltaY / CLICK.lines : e.deltaMode === 2 ? e.deltaY * screen() : e.deltaY / CLICK.px;
    const rows = Math.trunc(wheel);
    wheel -= rows;
    if (rows) by(rows);
  }, { passive: false });

  // Touch: a drag moves the text in row steps, with no momentum.
  let touch;
  el.addEventListener('touchstart', (e) => { touch = { y: e.touches[0].clientY, top: el.scrollTop }; }, { passive: true });
  el.addEventListener('touchmove', (e) => {
    if (!touch || max() <= 0) return;
    e.preventDefault();
    to(touch.top + touch.y - e.touches[0].clientY);
  }, { passive: false });

  // The bar: an arrow moves a row, a click on the track a screen (held, both repeat if `repeat`);
  // the filled part can be dragged.
  bar.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    if (e.target === thumb) {
      const y = e.clientY, top = el.scrollTop, per = el.scrollHeight / track.clientHeight;
      const move = (m) => to(top + (m.clientY - y) * per);
      bar.setPointerCapture(e.pointerId);
      bar.addEventListener('pointermove', move);
      bar.addEventListener('pointerup', () => bar.removeEventListener('pointermove', move), { once: true });
      return;
    }
    const step = e.target === up ? () => by(-1) : e.target === dn ? () => by(1)
      : () => by((e.clientY > thumb.getBoundingClientRect().top ? 1 : -1) * screen());
    step();
    if (!repeat) return;
    let timer = setTimeout(function again() { step(); timer = setTimeout(again, REPEAT.every); }, REPEAT.after);
    const stop = () => clearTimeout(timer);
    addEventListener('pointerup', stop, { once: true });
    addEventListener('pointercancel', stop, { once: true });
  });

  // A box's bar is in its label, whose click would focus the box, and scroll it to the caret.
  bar.addEventListener('click', (e) => e.preventDefault());

  el.addEventListener('scroll', update);
  addEventListener('resize', update);
  new ResizeObserver(update).observe(el);
  update();
  return update;
}
