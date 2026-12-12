// The app's view: index.html's elements per state of ./app.ts. The boot screen (`loading`,
// `error`) is docs/ui/'s; the reading states are still the bare app's plain sections, until Phase 5
// gives them docs/ui/'s screens. The state machine stays.
import { isPanel, type App, type Load, type State } from "./app";
import { failure, megabytes, meter } from "./boot";
import { hex8 } from "./engine/protocol";
import { command } from "./keys";

/** The element `id` of `doc`. */
const elementOf = (doc: Document) => <T extends HTMLElement>(id: string) => doc.getElementById(id) as T;

/** Fills in what `load` loads, `model` naming its GGUF, and returns a function that draws a state. */
export function view(doc: Document, load: Load, model: string): (state: State) => void {
  const byId = elementOf(doc);
  // Unchanged text isn't written again: the boot screen draws every frame while loading.
  const text = (id: string, value: string) => {
    const element = byId(id);
    if (element.textContent !== value) element.textContent = value;
  };
  const enable = (id: string, on: boolean) => (byId<HTMLButtonElement>(id).disabled = !on);

  text("edition", load.edition);
  text("selftest-edition", load.edition);
  text("model", model.toUpperCase());
  text("gguf", load.gguf.slice(0, 8));
  text("engine", load.engine ? `WASM, 1 THREAD, ${load.engine.slice(0, 8)}` : "NOT BUILT: python tools/engine.py build");

  return (state) => {
    const reading = state.name !== "loading" && state.name !== "error";
    doc.body.classList.toggle("crt-boot", !reading);
    byId("loading").hidden = state.name !== "loading";
    byId("error").hidden = state.name !== "error";
    byId("home").hidden = state.name !== "home";
    byId("find").hidden = state.name !== "find";
    byId("selftest").hidden = state.name !== "selftest";
    byId("document").hidden = !reading || state.name === "home" || isPanel(state.name);

    switch (state.name) {
      case "loading":
        // The meters' widths: docs/ui/reference.html's, desktop and mobile.
        text("meter", meter(state.done, state.total, 40));
        text("meter-m", meter(state.done, state.total, 16));
        text("bytes", megabytes(state.done, state.total));
        return;
      case "error": {
        const { step, headline, advice } = failure(state.error.name);
        text("step", step);
        text("headline", headline);
        text("advice", advice);
        text("failure", `${state.error.name}: ${state.error.message}`);
        // Enter retries.
        byId("retry").focus();
        return;
      }
    }

    text("notice", state.notice ?? "");
    text("find-off", state.findOff ? `Find is off: ${state.findOff}` : "");
    enable("find-submit", !state.findOff);
    enable("selftest-run", !state.findOff && !(state.name === "selftest" && state.running));
    switch (state.name) {
      case "home":
        text("cap", state.cap.toLocaleString("en"));
        // Hidden, but the keys press them.
        for (const id of ["prev", "next", "stop"]) enable(id, false);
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
      case "selftest": {
        const { result } = state;
        const failed = result && `Fail: it came back as ${JSON.stringify(result.text)}, at ${result.shortest || "no address"}`;
        text("selftest-status", state.running ? "Running" : result?.pass ? "Pass" : (failed ?? ""));
        const fields = {
          address: result?.address,
          tokens: result && String(result.tokens),
          bits: result?.bits.toFixed(1),
          fingerprint: result?.fingerprint === undefined ? undefined : hex8(result.fingerprint),
        };
        for (const [field, value] of Object.entries(fields)) text(`selftest-${field}`, value ?? "");
        enable("selftest-stop", state.running);
        break;
      }
      default: {
        const { page } = state;
        const bits = page.pieces.reduce((sum, p) => sum + p.bits, 0);
        const where = `Page ${page.page} of ${page.pages}, ${page.tokens} tokens, ${bits.toFixed(1)} bits on this page, address ${page.address.length} characters`;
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
        // A span per token, its bits as its title (docs/ui/README.md#surprisal-shading).
        byId("text").replaceChildren(
          ...page.pieces.map(({ text, bits }) => {
            const span = doc.createElement("span");
            span.textContent = text;
            span.title = `${bits.toFixed(2)} bits`;
            return span;
          }),
        );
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
  on("find-back", () => app.back());
  on("selftest-run", () => void app.selfTest());
  on("selftest-stop", () => app.stop());
  on("selftest-back", () => app.back());
  on("open-found", () => {
    const state = app.state;
    if (state.name === "find" && state.found) void app.open(state.found.address);
  });

  // A key presses its button, so it does nothing where the button is off.
  const BUTTON = { random: "random", prev: "prev", next: "next", stop: "stop" } as const;
  doc.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const typing = event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement;
    const action = command(event.key, app.state.name, typing);
    if (!action) return;
    event.preventDefault();
    // Held, only the arrows repeat: a held F3 would open a document, and push a history entry, per repeat.
    if (event.repeat && action !== "prev" && action !== "next") return;
    if (action === "find") return byId<HTMLFormElement>("find-form").text.focus();
    // Each panel has its own Back.
    if (action === "back") return byId(`${app.state.name}-back`).click();
    if (action !== "open") return byId(BUTTON[action]).click();
    // In find, what it found; otherwise the address typed, or the field to type it in.
    if (app.state.name === "find") return byId("open-found").click();
    const form = byId<HTMLFormElement>("open");
    if (form.address.value.trim()) form.requestSubmit();
    else form.address.focus();
  });
}
