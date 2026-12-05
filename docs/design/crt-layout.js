// The Likely Library: picks the page layout mode. Pair with crt.css; rules in docs/design/UI.md.
//
//   desktop  the monitor is 4:3 and fits the window height (capped at --cap), bands beside it
//   stacked  bands would be narrower than --band-min: they go under the monitor
//   mobile   a screen row would be shorter than --min-row: the screen fills the viewport
//
// Usage: import { watchLayout } from './crt-layout.js'; watchLayout(document.body);

export function fitLayout(root = document.body) {
  const cs = getComputedStyle(root),
    px = (v) => parseFloat(cs.getPropertyValue(v));
  const W = innerWidth,
    H = innerHeight;
  const pad = px('--pad'),
    gap = px('--gap'),
    bezel = px('--bezel');
  const byHeight = ((H - 2 * pad - 2 * bezel) * 4) / 3 + 2 * bezel; // monitor width that fits the height
  const stacked = (W - byHeight - 4 * gap) / 2 < px('--band-min');
  const width = Math.min(px('--cap'), stacked ? Math.min(byHeight, W - 2 * gap) : byHeight);
  const row = ((width - 2 * bezel) * 3) / 4 / px('--rows');
  const mobile = row < px('--min-row');
  root.classList.toggle('crt-mobile', mobile);
  root.classList.toggle('crt-stacked', stacked && !mobile);
  if (!mobile) root.classList.remove('crt-sheet-open');
  root.style.setProperty('--screen-w', width + 'px');
  return { mode: mobile ? 'mobile' : stacked ? 'stacked' : 'desktop', width, row };
}

export function watchLayout(root = document.body, onChange = () => {}) {
  const fit = () => onChange(fitLayout(root));
  addEventListener('resize', fit);
  document.fonts?.ready.then(fit);
  // mobile: the menu key opens the bands as a sheet
  root.addEventListener('click', (e) => {
    if (e.target.closest('.crt-menu')) root.classList.add('crt-sheet-open');
    else if (e.target.closest('.crt-sheet-close')) root.classList.remove('crt-sheet-open');
  });
  fit();
}

// Address field: a textarea that grows to fit its text, up to the CSS max-height (3 rows).
// CSS `field-sizing: content` does this where supported; this covers the other browsers.
export function autoSize(textarea) {
  if (CSS.supports('field-sizing', 'content')) return;
  const fit = () => {
    textarea.style.height = 'auto';
    textarea.style.height = textarea.scrollHeight + 'px';
  };
  textarea.addEventListener('input', fit);
  addEventListener('resize', fit);
  fit();
  return fit;
}
