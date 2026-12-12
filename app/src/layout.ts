// Picks the page's layout mode, ported from docs/ui/crt-layout.js; the rules are in
// docs/ui/README.md#page-layout, the numbers in ./crt.css's variables.
//
//   desktop  the monitor is 4:3 and fits the window height (capped at --cap), bands beside it
//   stacked  bands would be narrower than --band-min: they go under the monitor
//   mobile   a screen row would be shorter than --min-row: the screen fills the viewport

export type Mode = "desktop" | "stacked" | "mobile";

/** The mode for a `width` × `height` window, and the monitor's width, given crt.css's variables
 * (`px` reads one, in pixels). */
export function fit(width: number, height: number, px: (name: string) => number): { mode: Mode; monitor: number } {
  const [pad, gap, bezel] = [px("--pad"), px("--gap"), px("--bezel")];
  // The monitor's width that fits the height.
  const byHeight = ((height - 2 * pad - 2 * bezel) * 4) / 3 + 2 * bezel;
  const stacked = (width - byHeight - 4 * gap) / 2 < px("--band-min");
  const monitor = Math.min(px("--cap"), stacked ? Math.min(byHeight, width - 2 * gap) : byHeight);
  const row = ((monitor - 2 * bezel) * 3) / 4 / px("--rows");
  const mode = row < px("--min-row") ? "mobile" : stacked ? "stacked" : "desktop";
  return { mode, monitor };
}

/** Keeps `root`'s layout mode and monitor width fitted to the window. */
export function watchLayout(root: HTMLElement): void {
  const apply = () => {
    const style = getComputedStyle(root);
    const { mode, monitor } = fit(innerWidth, innerHeight, (name) => parseFloat(style.getPropertyValue(name)));
    // Before crt.css is in, its variables are empty: crt.css's own fallback width stands until then.
    if (!Number.isFinite(monitor)) return;
    root.classList.toggle("crt-mobile", mode === "mobile");
    root.classList.toggle("crt-stacked", mode === "stacked");
    root.style.setProperty("--screen-w", `${monitor}px`);
  };
  addEventListener("resize", apply);
  // A module script needn't wait for the stylesheets (WebKit doesn't); `load` does.
  addEventListener("load", apply, { once: true });
  apply();
}

/** Keeps `textarea` sized to its text, up to crt.css's max-height, where `field-sizing: content`
 * isn't supported (docs/ui/crt-layout.js); returns the refit to call after setting its value. */
export function autoSize(textarea: HTMLTextAreaElement): (() => void) | undefined {
  if (CSS.supports("field-sizing", "content")) return;
  const fit = () => {
    // Hidden, it measures 0: left as it was, and refit when shown.
    if (!textarea.getClientRects().length) return;
    textarea.style.height = "auto";
    textarea.style.height = `${textarea.scrollHeight}px`;
  };
  textarea.addEventListener("input", fit);
  addEventListener("resize", fit);
  fit();
  return fit;
}
