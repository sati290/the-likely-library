// The bare app's view: plain elements, browser defaults, one section of index.html per state of
// ./app.ts. Phase 5 replaces it with docs/ui/'s screens; the state machine stays.
import type { Load, State } from "./app";

/** What to do about a failed load, by the worker protocol's error name. */
const ADVICE: Record<string, string> = {
  Download: "A file didn't download. Check the connection, then retry.",
  File: "The weights weren't the file they should be; any copy kept was dropped. Retry downloads them again.",
  Memory: "The browser couldn't give the engine enough memory. Close other tabs, then retry.",
};
const RETRY = "The engine stopped. Retry starts it again.";

const MB = 1_000_000;

/** Fills in what `load` loads and returns a function that draws a state. */
export function view(doc: Document, load: Load): (state: State) => void {
  const byId = <T extends HTMLElement>(id: string) => doc.getElementById(id) as T;
  const text = (id: string, value: string) => (byId(id).textContent = value);

  text("edition", load.edition);
  text("gguf", load.gguf);
  text("engine", load.engine ? `${load.edition}/${load.engine}` : "not built: python tools/engine.py build");

  const sections = ["loading", "error", "home"] as const;
  return (state) => {
    for (const name of sections) byId(name).hidden = name !== state.name;
    // The boot screen: the edition's parts, while it loads or if it failed to.
    byId("boot").hidden = state.name === "home";
    switch (state.name) {
      case "loading": {
        const progress = byId<HTMLProgressElement>("progress");
        // Indeterminate until the download's length is known.
        if (state.total) [progress.max, progress.value] = [state.total, state.done];
        else progress.removeAttribute("value");
        text("bytes", state.total ? `${(state.done / MB).toFixed(1)} of ${(state.total / MB).toFixed(1)} MB` : "");
        break;
      }
      case "error":
        text("advice", ADVICE[state.error.name] ?? RETRY);
        text("failure", `${state.error.name}: ${state.error.message}`);
        break;
      case "home":
        text("cap", state.cap.toLocaleString("en"));
        break;
    }
  };
}
