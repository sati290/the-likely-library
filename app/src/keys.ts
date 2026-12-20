// The function keys, apart from the DOM: what each does in each state. The
// view (./view.ts) listens for them.
import { isPanel, type State } from "./app";

export type Command = "help" | "open" | "random" | "find" | "options" | "prev" | "next" | "stop" | "back" | "selftest";

/** The view's panel over the screen, if one is open: help or options. */
export type Over = "help" | "options";

/** What a key does, by `KeyboardEvent.key`, in state `state` (`find` too while the view's find box
 * is open), `typing` in a text field, `over` it the view's panel. Arrows and Esc are the field's while
 * typing, but Esc still leaves find and the self-test. Esc and the panel's own key close a panel,
 * and the other keys do what they do under it; in options, T runs the self-test, and the arrows
 * are options' own (`optionKey`). F5 from the self-test goes back to options. */
export function command(key: string, state: State["name"], typing: boolean, over?: Over): Command | undefined {
  if (state === "loading" || state === "error") return;
  if (over === "help" && (key === "Escape" || key === "F1")) return "help";
  if (over === "options") {
    if (key === "Escape" || key === "F5") return "options";
    if (!typing && (key === "t" || key === "T")) return "selftest";
    if (key.startsWith("Arrow")) return;
  }
  const finding = state === "find";
  const panel = isPanel(state);
  switch (key) {
    case "F1":
      return "help";
    case "F2":
      return "open";
    case "F3":
      return "random";
    case "F4":
      return finding ? "back" : "find";
    case "F5":
      return "options";
    case "Escape":
      return panel ? "back" : typing ? undefined : "stop";
    case "ArrowLeft":
    case "ArrowRight":
      if (typing || panel) return;
      return key === "ArrowLeft" ? "prev" : "next";
  }
}

/** A key in the options panel: ↑↓ choose a row, ←→ change it, Enter (or space) toggles, cycles
 * or runs it, as a tap does. */
export type OptionKey = { choose: -1 | 1 } | { change: -1 | 0 | 1 };

/** What `key` does in the options panel, unless typed in a field. */
export function optionKey(key: string, typing: boolean): OptionKey | undefined {
  if (typing) return;
  switch (key) {
    case "ArrowUp":
      return { choose: -1 };
    case "ArrowDown":
      return { choose: 1 };
    case "ArrowLeft":
      return { change: -1 };
    case "ArrowRight":
      return { change: 1 };
    case "Enter":
    case " ":
      return { change: 0 };
  }
}

/** What the address box keeps of `typed`: only address characters,
 * `0-9a-v` lowercased, so any key typed makes an address; a leading `0.`, as links show it, goes,
 * typed or pasted, so `0.5` typed a key at a time is `5`, as pasted. */
export const addressOf = (typed: string): string => addressChars(typed.replace(/^\s*0\./, ""));

/** The address characters in `text`, lowercased. */
export const addressChars = (text: string): string => text.replace(/[^0-9a-v]/gi, "").toLowerCase();

/** A scroll of the document area: a row, a screen or to an end, up (-1) or down (1). */
export type Scroll = { by: "row" | "screen" | "end"; dir: -1 | 1 };

/** How a key scrolls the document area (docs/decisions/0063-scroll-by-rows-with-a-tui-scrollbar.md), where it's shown and nothing
 * is typed: not while loading, nor under a panel or the self-test. ← and → turn the page instead. */
export function scroll(key: string, state: State["name"], typing: boolean, over?: Over): Scroll | undefined {
  if (typing || over || state === "loading" || state === "error" || state === "selftest") return;
  switch (key) {
    case "ArrowUp":
      return { by: "row", dir: -1 };
    case "ArrowDown":
      return { by: "row", dir: 1 };
    case "PageUp":
      return { by: "screen", dir: -1 };
    case "PageDown":
    case " ":
      return { by: "screen", dir: 1 };
    case "Home":
      return { by: "end", dir: -1 };
    case "End":
      return { by: "end", dir: 1 };
  }
}
