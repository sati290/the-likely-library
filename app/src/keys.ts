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
