// The bare app (index.html): the state machine (./app.ts) on the engine's Web Worker, drawn by
// ./view.ts. It loads the build's edition (virtual:edition, edition.ts) as soon as it opens.
import edition from "virtual:edition";
import { App, type Load, type State } from "./app";
import { EngineClient } from "./engine/client";
import { controls, view } from "./view";

const load: Load = { edition: edition.name, engine: edition.engine, gguf: edition.gguf };
// Mode engine only, for e2e/: another GGUF of the edition (the tiny model) and its cap, from the
// query. Other builds drop this.
if (import.meta.env.MODE === "engine") {
  const query = new URLSearchParams(location.search);
  load.gguf = query.get("gguf") ?? load.gguf;
  const cap = Number(query.get("cap"));
  if (cap > 0) load.cap = cap;
}

const draw = view(document, load);
/** The state to draw at the next frame: tokens come faster than frames. */
let pending: State | undefined;
const app = new App(load, EngineClient.spawn, (state) => {
  if (!pending)
    requestAnimationFrame(() => {
      // Cleared first: a draw that throws mustn't stop every frame after it.
      const state = pending!;
      pending = undefined;
      draw(state);
    });
  pending = state;
});
controls(document, app);
void app.load();
