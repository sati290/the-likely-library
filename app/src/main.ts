// The app (index.html): the state machine (./app.ts) on the engine's Web Worker, drawn by
// ./view.ts. It loads the build's edition (virtual:edition, edition.ts) as soon as it opens, and
// opens the address in the URL (./url.ts), which follows the document open.
import "@fontsource/ibm-plex-mono";
import "@fontsource/share-tech-mono";
import "@fontsource/vt323";
import edition from "virtual:edition";
import { App, type Load, type State } from "./app";
import "./crt.css";
import { EngineClient } from "./engine/client";
import { watchLayout } from "./layout";
import { format, parse, route } from "./url";
import { controls, View } from "./view";

const load: Load = { edition: edition.name, engine: edition.engine, gguf: edition.gguf };
/** The GGUF's name, for the boot screen. */
let model = edition.model;
// Mode engine only, for e2e/: another GGUF of the edition (the tiny model) and its cap, from the
// query. Other builds drop this.
if (import.meta.env.MODE === "engine") {
  const query = new URLSearchParams(location.search);
  const gguf = query.get("gguf");
  if (gguf) [load.gguf, model] = [gguf, "from the URL"];
  const cap = Number(query.get("cap"));
  if (cap > 0) load.cap = cap;
}

watchLayout(document.body);
const view = new View(document, load, model);
/** The state to draw at the next frame: tokens come faster than frames. */
let pending: State | undefined;
/** The address of the document last shown, to tell a newly opened one. */
let shown: string | undefined;
const app = new App(load, EngineClient.spawn, (state) => {
  // The raw error, for a report: the error popup shows only its name for it.
  const error = state.name === "error" ? state.error : "failure" in state ? state.failure?.error : undefined;
  if (error) console.error(`${error.name}: ${error.message}`);
  // A document opened by the reader gets a history entry; one opened from the URL is in it already.
  if (state.name === "home") shown = undefined;
  else if ("page" in state && state.page.address !== shown) {
    shown = state.page.address;
    const link = parse(location.hash);
    if (link.address !== shown || link.edition !== load.edition) history.pushState(null, "", format(load.edition, shown));
  }
  if (!pending)
    requestAnimationFrame(() => {
      // Cleared first: a draw that throws mustn't stop every frame after it.
      const state = pending!;
      pending = undefined;
      view.draw(state);
    });
  pending = state;
}, edition.selftest);
controls(document, app, view);
/** Opens the URL's address, or goes home: at start, after a link is pasted, and on back/forward. */
const follow = () => {
  const to = route(parse(location.hash), load.edition);
  if ("open" in to) void app.open(to.open, true);
  else app.close(to.foreign);
};
addEventListener("hashchange", follow);
void app.load();
// Waits for the load.
follow();
