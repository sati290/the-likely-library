// The boot screen's text (docs/ui/README.md#states, `loading` and `error`), apart from the DOM:
// ./view.ts draws it.

const MB = 1_000_000;

/** A text meter `width` columns wide, `done` of `total` filled, rounded down so it's full only when
 * done; empty while `total` is unknown (0). */
export function meter(done: number, total: number, width: number): string {
  const filled = total ? Math.min(width, Math.floor((done / total) * width)) : 0;
  return "█".repeat(filled) + "░".repeat(width - filled);
}

/** The download so far in whole MB, `74 / 145 MB`, or `74 MB` while `total` is unknown (0). What's
 * done is rounded down, so it reads as the total only once it's all there. */
export function megabytes(done: number, total: number): string {
  if (!total) return `${Math.floor(done / MB)} MB`;
  const all = Math.round(total / MB);
  return `${done >= total ? all : Math.floor(done / MB)} / ${all} MB`;
}

/** The load's failures, by the worker protocol's error name: the step, and what to do. A
 * `Download` is the engine's or the GGUF's. */
const LOAD: Record<string, [step: string, advice: string]> = {
  Download: ["DOWNLOADING", "A file didn't download. Check the connection, then retry."],
  File: ["CHECKING WEIGHTS", "The weights weren't the file they should be; any copy kept was dropped. Retry downloads them again."],
  Memory: ["STARTING ENGINE", "The browser couldn't give the engine enough memory. Close other tabs, then retry."],
};

/** What failed, by the worker protocol's error name: the step it failed in, a headline, and what
 * to do about it. Any other name is the engine stopping, whose retry starts it again. */
export function failure(name: string): { step: string; headline: string; advice: string } {
  const load = Object.hasOwn(LOAD, name) ? LOAD[name] : undefined;
  if (!load) return { step: "ENGINE", headline: "THE ENGINE STOPPED", advice: "Retry starts it again." };
  const [step, advice] = load;
  return { step, headline: "COULD NOT LOAD THE MODEL", advice };
}
