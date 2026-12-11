// The boot screen's text (docs/ui/README.md#states, `loading` and `error`), apart from the DOM:
// ./view.ts draws it.

const MB = 1_000_000;

/** A text meter `width` columns wide, `done` of `total` filled; empty while `total` is unknown (0). */
export function meter(done: number, total: number, width: number): string {
  const filled = total ? Math.min(width, Math.round((done / total) * width)) : 0;
  return "█".repeat(filled) + "░".repeat(width - filled);
}

/** The download so far in whole MB: `74 / 145 MB`, or `74 MB` while `total` is unknown (0). */
export const megabytes = (done: number, total: number): string =>
  total ? `${Math.round(done / MB)} / ${Math.round(total / MB)} MB` : `${Math.round(done / MB)} MB`;

/** What failed, by the worker protocol's error name: the step it failed in, a headline, and what
 * to do about it. Any other name is the engine stopping, whose retry starts it again. */
export function failure(name: string): { step: string; headline: string; advice: string } {
  const load = "COULD NOT LOAD THE MODEL";
  switch (name) {
    case "Download":
      return { step: "FETCHING WEIGHTS", headline: load, advice: "A file didn't download. Check the connection, then retry." };
    case "File":
      return {
        step: "CHECKING WEIGHTS",
        headline: load,
        advice: "The weights weren't the file they should be; any copy kept was dropped. Retry downloads them again.",
      };
    case "Memory":
      return {
        step: "STARTING ENGINE",
        headline: load,
        advice: "The browser couldn't give the engine enough memory. Close other tabs, then retry.",
      };
    default:
      return { step: "ENGINE", headline: "THE ENGINE STOPPED", advice: "Retry starts it again." };
  }
}
