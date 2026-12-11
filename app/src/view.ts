// The bare app's view: plain elements, browser defaults, a section of index.html per state of
// ./app.ts. Phase 5 replaces it with docs/ui/'s screens; the state machine stays.
import type { App, Load, State } from "./app";
import { hex8 } from "./engine/protocol";

/** What to do about a failure, by the worker protocol's error name. */
const ADVICE: Record<string, string> = {
  Download: "A file didn't download. Check the connection, then retry.",
  File: "The weights weren't the file they should be; any copy kept was dropped. Retry downloads them again.",
  Memory: "The browser couldn't give the engine enough memory. Close other tabs, then retry.",
};
const RETRY = "The engine stopped. Retry starts it again.";

const MB = 1_000_000;

/** The element `id` of `doc`. */
const elementOf = (doc: Document) => <T extends HTMLElement>(id: string) => doc.getElementById(id) as T;

/** Fills in what `load` loads and returns a function that draws a state. */
export function view(doc: Document, load: Load): (state: State) => void {
  const byId = elementOf(doc);
  const text = (id: string, value: string) => (byId(id).textContent = value);
  const enable = (id: string, on: boolean) => (byId<HTMLButtonElement>(id).disabled = !on);

  text("edition", load.edition);
  text("gguf", load.gguf);
  text("engine", load.engine ? `${load.edition}/${load.engine}` : "not built: python tools/engine.py build");

  return (state) => {
    const reading = state.name !== "loading" && state.name !== "error";
    byId("boot").hidden = reading;
    byId("loading").hidden = state.name !== "loading";
    byId("error").hidden = state.name !== "error";
    byId("library").hidden = !reading;
    byId("home").hidden = state.name !== "home";
    byId("find").hidden = state.name !== "find";
    byId("document").hidden = !reading || state.name === "home" || state.name === "find";

    switch (state.name) {
      case "loading": {
        const progress = byId<HTMLProgressElement>("progress");
        // Indeterminate until the download's length is known.
        if (state.total) [progress.max, progress.value] = [state.total, state.done];
        else progress.removeAttribute("value");
        text("bytes", state.total ? `${(state.done / MB).toFixed(1)} of ${(state.total / MB).toFixed(1)} MB` : "");
        return;
      }
      case "error":
        text("advice", ADVICE[state.error.name] ?? RETRY);
        text("failure", `${state.error.name}: ${state.error.message}`);
        return;
    }

    text("notice", state.notice ?? "");
    text("find-off", state.findOff ? `Find is off: ${state.findOff}` : "");
    enable("find-submit", !state.findOff);
    switch (state.name) {
      case "home":
        text("cap", state.cap.toLocaleString("en"));
        break;
      case "find": {
        const { found } = state;
        const steps = state.total ? `, step ${state.done} of ${state.total}` : "";
        text(
          "find-status",
          state.finding
            ? `Finding${steps}`
            : found
              ? `Found: ${found.tokens} tokens${found.dropped ? ", some bytes dropped" : ""}`
              : "",
        );
        text("found", found?.address ?? "");
        enable("open-found", Boolean(found));
        enable("find-stop", state.finding);
        break;
      }
      default: {
        const { page } = state;
        const where = `Page ${page.page} of ${page.pages}, ${page.tokens} tokens, address ${page.address.length} characters`;
        text(
          "status",
          {
            retrieving: `Retrieving page ${page.page}, ${page.tokens} tokens`,
            page: where,
            stopped: `${where}: stopped, Next carries on`,
            end: `${where}: end of text`,
            limit: `${where}: token limit`,
          }[state.name],
        );
        text("text", page.text);
        text(
          "ending",
          state.name === "end"
            ? `End of text. Shortest address ${state.shortest}, fingerprint ${hex8(state.fingerprint)}`
            : state.name === "limit"
              ? `Token limit: documents stop at ${state.cap.toLocaleString("en")} tokens. Fingerprint ${hex8(state.fingerprint)}`
              : "",
        );
        enable("prev", state.name !== "retrieving" && page.page > 1);
        // End and limit are only ever the last page.
        enable("next", state.name === "page" || state.name === "stopped");
        enable("stop", state.name === "retrieving");
      }
    }
  };
}

/** What a key does, by `KeyboardEvent.key`, in state `state`, `typing` in a text field: the keys of
 * docs/ui/README.md#the-screen. F1 (help) waits for Phase 5. Arrows and Esc are the field's while
 * typing, but Esc still leaves find. */
export function command(key: string, state: State["name"], typing: boolean): "open" | "random" | "find" | "prev" | "next" | "stop" | "back" | undefined {
  if (state === "loading" || state === "error") return;
  const finding = state === "find";
  switch (key) {
    case "F2":
      return "open";
    case "F3":
      return "random";
    case "F4":
      return finding ? "back" : "find";
    case "Escape":
      return finding ? "back" : typing ? undefined : "stop";
    case "ArrowLeft":
      return typing || finding ? undefined : "prev";
    case "ArrowRight":
      return typing || finding ? undefined : "next";
  }
}

/** Wires index.html's controls to `app`. */
export function controls(doc: Document, app: App): void {
  const byId = elementOf(doc);
  const on = (id: string, f: () => void) => byId(id).addEventListener("click", f);
  const submit = (id: string, field: string, f: (value: string) => void) =>
    byId<HTMLFormElement>(id).addEventListener("submit", (event) => {
      event.preventDefault();
      f(String(new FormData(event.target as HTMLFormElement).get(field)));
    });

  on("retry", () => void app.load());
  submit("open", "address", (address) => void app.open(address.trim()));
  on("random", () => void app.random());
  submit("find-form", "text", (text) => void app.find(text));
  on("prev", () => app.prev());
  on("next", () => void app.next());
  on("stop", () => app.stop());
  on("find-stop", () => app.stop());
  on("back", () => app.back());
  const openFound = () => {
    const state = app.state;
    if (state.name === "find" && state.found) void app.open(state.found.address);
  };
  on("open-found", openFound);

  const field = (form: string, name: string) => byId<HTMLFormElement>(form).elements.namedItem(name) as HTMLInputElement;
  doc.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const typing = event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement;
    const action = command(event.key, app.state.name, typing);
    if (!action) return;
    event.preventDefault();
    switch (action) {
      case "open": {
        // In find, what it found; otherwise the address typed, or the field to type it in.
        if (app.state.name === "find") return openFound();
        const address = field("open", "address");
        if (address.value.trim()) void app.open(address.value.trim());
        else address.focus();
        return;
      }
      case "random":
        return void app.random();
      case "find":
        return field("find-form", "text").focus();
      case "prev":
        return app.prev();
      case "next":
        return void app.next();
      case "stop":
        return app.stop();
      case "back":
        return app.back();
    }
  });
}
