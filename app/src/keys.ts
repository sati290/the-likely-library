// The keys of docs/ui/README.md#the-screen, apart from the DOM: what each does in each state. The
// view (./view.ts) listens for them.
import { isPanel, type State } from "./app";

export type Command = "help" | "open" | "random" | "find" | "prev" | "next" | "stop" | "back" | "selftest";

/** What a key does, by `KeyboardEvent.key`, in state `state` (`find` too while the view's find box
 * is open), `typing` in a text field, `help` open over it. Arrows and Esc are the field's while
 * typing, but Esc still leaves find and the self-test. In help, Esc and F1 close it, T runs the
 * self-test, and the other keys do what they do under it. */
export function command(key: string, state: State["name"], typing: boolean, help = false): Command | undefined {
  if (state === "loading" || state === "error") return;
  if (help && (key === "Escape" || key === "F1")) return "help";
  if (help && !typing && (key === "t" || key === "T")) return "selftest";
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
    case "Escape":
      return panel ? "back" : typing ? undefined : "stop";
    case "ArrowLeft":
    case "ArrowRight":
      if (typing || panel) return;
      return key === "ArrowLeft" ? "prev" : "next";
  }
}

/** What the address box keeps of `typed` (docs/ui/README.md#the-screen): only address characters,
 * `0-9a-v` lowercased, so any key typed makes an address; a leading `0.`, as links show it, goes,
 * typed or pasted, so `0.5` typed a key at a time is `5`, as pasted. */
export const addressOf = (typed: string): string => addressChars(typed.replace(/^\s*0\./, ""));

/** Bits per address character (docs/decisions/0001-base32-address.md). */
export const CHAR_BITS = 5;

/** The address characters in `text`, lowercased. */
export const addressChars = (text: string): string => text.replace(/[^0-9a-v]/gi, "").toLowerCase();

/** A scroll of the document area: a row, a screen or to an end, up (-1) or down (1). */
export type Scroll = { by: "row" | "screen" | "end"; dir: -1 | 1 };

/** How a key scrolls the document area (docs/ui/README.md#scrolling), where it's shown and nothing
 * is typed: not while loading, nor under help or the self-test. ← and → turn the page instead. */
export function scroll(key: string, state: State["name"], typing: boolean, help = false): Scroll | undefined {
  if (typing || help || state === "loading" || state === "error" || state === "selftest") return;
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
