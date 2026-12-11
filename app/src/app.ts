// The app's logic, apart from the DOM: a state machine over the engine's worker, its states named
// as in docs/ui/README.md#states, which a view (./view.ts) draws. Phase 5 swaps the view; this
// stays (docs/decisions/0045-app-typescript-vite.md).
import type { EngineClient } from "./engine/client";
import type { Job } from "./engine/protocol";

/** What the app needs of the worker. */
export type Client = Pick<EngineClient, "load" | "terminate">;

/** The load job: the edition's engine and GGUF, by hash. */
export type Load = Omit<Extract<Job, { type: "load" }>, "type">;

export type State =
  /** The boot screen: the engine and the GGUF loading, `done` of `total` bytes (0 before the
   * download's length is known). */
  | { name: "loading"; done: number; total: number }
  /** The library open, no document yet; documents hold up to `cap` tokens. */
  | { name: "home"; cap: number }
  /** The boot screen with what failed: `error.name` as the worker protocol names it
   * (`Download`, `File`, `Memory`, `Trap`, `Worker`, …). Retry loads in a new worker. */
  | { name: "error"; error: { name: string; message: string } };

/** The state the app starts in, and each load starts from. */
const LOADING: State = { name: "loading", done: 0, total: 0 };

export class App {
  #state = LOADING;
  #client: Client | undefined;
  readonly #load: Load;
  readonly #spawn: () => Client;
  readonly #onChange: (state: State) => void;

  /** `spawn` gives a client on a new worker: one per load (docs/decisions/0052-only-find-slot-fallible.md).
   * `onChange` sees every change of state: the view. */
  constructor(load: Load, spawn: () => Client, onChange: (state: State) => void) {
    this.#load = load;
    this.#spawn = spawn;
    this.#onChange = onChange;
  }

  get state(): State {
    return this.#state;
  }

  #set(state: State) {
    this.#state = state;
    this.#onChange(state);
  }

  /** Loads the edition in a new worker, the last one terminated: at start, and the error screen's
   * retry. */
  async load(): Promise<void> {
    this.#client?.terminate();
    let client: Client;
    try {
      client = this.#client = this.#spawn();
    } catch (error) {
      // No worker to load in (the browser refused one): the error screen, whose retry tries again.
      this.#client = undefined;
      return this.#fail(error);
    }
    /** Whether a later load has replaced this one, whose replies are then dropped. */
    const replaced = () => client !== this.#client;
    this.#set(LOADING);
    try {
      const loaded = await client.load(this.#load, (done, total) => {
        if (!replaced()) this.#set({ name: "loading", done, total });
      });
      if (replaced()) return;
      // Nothing stops a load but a new one, which `replaced` has dropped.
      if (loaded.type !== "loaded") throw new Error(`the load ended ${loaded.type}`);
      this.#set({ name: "home", cap: loaded.cap });
    } catch (error) {
      if (!replaced()) this.#fail(error);
    }
  }

  #fail(error: unknown) {
    const e = error instanceof Error ? error : new Error(String(error));
    this.#set({ name: "error", error: { name: e.name, message: e.message } });
  }
}
