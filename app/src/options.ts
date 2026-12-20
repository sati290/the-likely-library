// The options panel's rows, apart from the DOM: the reader's settings, which are the root's
// `data-phos`, `data-font` and `data-fx` that ./crt.css draws, and the rows that run something.
// The view (./view.ts) shows them and keeps them in the browser.

/** The settings, as the root's data attributes have them: `fx` is a space-separated set. */
export type Settings = { phos: string; font: string; fx: string };

/** index.html's settings, until the reader changes them. */
export const DEFAULTS: Settings = { phos: "amber", font: "vt", fx: "glow scan curve surprisal" };

/** Where the settings are kept, as JSON: index.html's inline script reads it too, before the first
 * paint. */
export const STORAGE_KEY = "likely-settings";

/** A row: a choice of values (`set`), an effect on or off (`fx`), or something it runs (`run`),
 * the HELP row only on phones, where no key opens help. `note` is shown beside it on desktop. */
export type Option = { label: string; note?: string } & (
  | { set: "phos" | "font"; values: readonly (readonly [string, string])[] }
  | { fx: string }
  | { run: "selftest" | "help"; phone?: boolean }
);

export const OPTIONS: readonly Option[] = [
  { set: "phos", label: "PHOSPHOR", values: [["amber", "AMBER"], ["green", "GREEN"], ["white", "WHITE"], ["cyan", "CYAN"]] },
  { set: "font", label: "FONT", values: [["vt", "VT323"], ["share", "SHARE TECH"], ["plex", "IBM PLEX"]] },
  { fx: "glow", label: "GLOW", note: "phosphor bloom" },
  { fx: "scan", label: "SCANLINES" },
  { fx: "curve", label: "CURVE", note: "rounded glass, dark corners" },
  { fx: "flicker", label: "FLICKER" },
  { fx: "surprisal", label: "SHADING", note: "the brighter a word, the less likely" },
  { run: "selftest", label: "SELF-TEST", note: "this browser decodes as every other" },
  { run: "help", label: "HELP", phone: true },
];

/** The rows the keys choose among: not the phone's, which come last. */
export const CHOOSABLE = OPTIONS.filter((option) => !("phone" in option && option.phone)).length;

/** The SELF-TEST row, chosen when the self-test goes back to options. */
export const SELFTEST_ROW = OPTIONS.findIndex((option) => "run" in option && option.run === "selftest");

const effects = (fx: string) => fx.split(/\s+/).filter(Boolean);

/** Whether effect `fx` is on. */
export const isOn = (settings: Settings, fx: string): boolean => effects(settings.fx).includes(fx);

/** `settings` with row `option` changed: a choice a value on (`dir` 1, or 0 as Enter) or back
 * (-1), wrapping; an effect flipped, whichever way. A row that runs something changes nothing. */
export function change(settings: Settings, option: Option, dir: -1 | 0 | 1): Settings {
  if ("set" in option) {
    const { values } = option;
    const at = values.findIndex(([value]) => value === settings[option.set]);
    // An unknown value (not in this version) goes to the first.
    const next = at < 0 ? 0 : (at + (dir || 1) + values.length) % values.length;
    return { ...settings, [option.set]: values[next][0] };
  }
  if ("fx" in option) {
    const on = effects(settings.fx);
    const fx = on.includes(option.fx) ? on.filter((f) => f !== option.fx) : [...on, option.fx];
    return { ...settings, fx: fx.join(" ") };
  }
  return settings;
}

/** The settings kept in `json`, each over the default where it's missing or not one this version
 * knows: what's kept may be from another version, or not JSON at all. */
export function restore(json: string | null): Settings {
  let kept: Partial<Record<keyof Settings, unknown>> = {};
  try {
    kept = Object(JSON.parse(json ?? "{}"));
  } catch {
    // Not JSON: the defaults.
  }
  const known = (set: "phos" | "font") => {
    const option = OPTIONS.find((o) => "set" in o && o.set === set) as Extract<Option, { set: unknown }>;
    const value = kept[set];
    return option.values.some(([v]) => v === value) ? (value as string) : DEFAULTS[set];
  };
  const fx = typeof kept.fx === "string" ? effects(kept.fx).filter((f) => OPTIONS.some((o) => "fx" in o && o.fx === f)).join(" ") : DEFAULTS.fx;
  return { phos: known("phos"), font: known("font"), fx };
}
