// The app's state machine (./app.ts) on fake clients: no worker, no engine, no DOM.
import { describe, expect, it } from "vitest";
import { App, type Client, type Load, type State } from "./app";
import { WorkerError } from "./engine/protocol";

const LOAD: Load = { edition: "test", engine: "e".repeat(64), gguf: "g".repeat(64) };

/** A client whose load the test ends by hand. */
function fake() {
  let progress: (done: number, total: number) => void = () => {};
  let settle!: { resolve: (outcome: unknown) => void; reject: (error: Error) => void };
  const client = {
    terminated: false,
    job: undefined as Load | undefined,
    load(job: Load, onProgress?: (done: number, total: number) => void) {
      client.job = job;
      progress = onProgress ?? progress;
      return new Promise((resolve, reject) => (settle = { resolve, reject }));
    },
    terminate() {
      client.terminated = true;
    },
    progress: (done: number, total: number) => progress(done, total),
    loaded: (cap: number) => settle.resolve({ type: "loaded", sha256: LOAD.gguf, cap }),
    fail: (name: string) => settle.reject(new WorkerError(name, `${name} failed`)),
  };
  return client;
}

/** An app on fake clients, each new one in `clients`, and every state it went through. */
function app() {
  const clients: ReturnType<typeof fake>[] = [];
  const states: State[] = [];
  const a = new App(
    LOAD,
    () => {
      clients.push(fake());
      return clients.at(-1)! as unknown as Client;
    },
    (s) => states.push(s),
  );
  return { app: a, clients, states };
}

describe("App", () => {
  it("loads with progress, then opens the library", async () => {
    const { app: a, clients, states } = app();
    const loading = a.load();
    expect(clients[0].job).toEqual(LOAD);
    clients[0].progress(10, 100);
    clients[0].progress(100, 100);
    clients[0].loaded(4096);
    await loading;
    expect(states).toEqual([
      { name: "loading", done: 0, total: 0 },
      { name: "loading", done: 10, total: 100 },
      { name: "loading", done: 100, total: 100 },
      { name: "home", cap: 4096 },
    ]);
    expect(a.state).toEqual({ name: "home", cap: 4096 });
  });

  it.each(["Download", "File", "Memory", "Trap", "Worker"])("goes to the error screen on a failed load (%s)", async (name) => {
    const { app: a, clients } = app();
    const loading = a.load();
    clients[0].fail(name);
    await loading;
    expect(a.state).toEqual({ name: "error", error: { name, message: `${name} failed` } });
  });

  it("retries in a new worker, the failed one terminated", async () => {
    const { app: a, clients } = app();
    const first = a.load();
    clients[0].fail("Download");
    await first;
    const retry = a.load();
    expect(clients).toHaveLength(2);
    expect(clients[0].terminated).toBe(true);
    expect(a.state).toEqual({ name: "loading", done: 0, total: 0 });
    clients[1].loaded(256);
    await retry;
    expect(a.state).toEqual({ name: "home", cap: 256 });
  });

  it("goes to the error screen when no worker starts", async () => {
    const states: State[] = [];
    const a = new App(
      LOAD,
      () => {
        throw new DOMException("no workers", "SecurityError");
      },
      (s) => states.push(s),
    );
    await a.load();
    expect(a.state).toEqual({ name: "error", error: { name: "SecurityError", message: "no workers" } });
  });

  it("drops what a replaced load says", async () => {
    const { app: a, clients, states } = app();
    const first = a.load();
    const second = a.load();
    clients[0].progress(5, 10);
    clients[0].fail("Worker");
    await first;
    clients[1].loaded(256);
    await second;
    expect(states).toEqual([
      { name: "loading", done: 0, total: 0 },
      { name: "loading", done: 0, total: 0 },
      { name: "home", cap: 256 },
    ]);
  });
});
