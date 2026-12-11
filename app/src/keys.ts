// The keys of docs/ui/README.md#the-screen, apart from the DOM: what each does in each state. The
// view listens for them; Phase 5's view keeps this.
import type { State } from "./app";

export type Command = "open" | "random" | "find" | "prev" | "next" | "stop" | "back";

/** What a key does, by `KeyboardEvent.key`, in state `state`, `typing` in a text field. F1 (help)
 * waits for Phase 5, and the self-test has no key yet. Arrows and Esc are the field's while
 * typing, but Esc still leaves find and the self-test. */
export function command(key: string, state: State["name"], typing: boolean): Command | undefined {
  if (state === "loading" || state === "error") return;
  const finding = state === "find";
  // The self-test's panel, like find, leaves with Esc and has no pages to turn.
  const panel = finding || state === "selftest";
  switch (key) {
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
