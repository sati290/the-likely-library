// The app's side of the worker protocol (./protocol.ts): each job as a promise of how it ended,
// with its progress and tokens passed to a callback. Nothing here waits on the engine.
import { WorkerError, type Job, type Outcome, type Progress, type Reply, type Request } from "./protocol";

export { WorkerError };

/** Where the client talks: a Worker, or a MessagePort in tests. */
export interface WorkerPort {
  postMessage(message: Request): void;
  onmessage: ((event: MessageEvent<Reply>) => void) | null;
  /** A Worker's: it failed to start, or threw outside a job. */
  onerror?: ((event: ErrorEvent) => void) | null;
  /** A Worker's: stops it. */
  terminate?(): void;
}

type Ended<T extends Outcome["type"]> = Extract<Outcome, { type: T }>;
/** `progress` replies passed on as `(done, total)`. */
const steps = (f?: (done: number, total: number) => void) => (r: Progress) => r.type === "progress" && f?.(r.done, r.total);

type Pending = { onProgress?: (reply: Progress) => void; resolve: (o: Outcome) => void; reject: (e: Error) => void };

export class EngineClient {
  #next = 0;
  #pending = new Map<number, Pending>();
  #terminated = false;
  readonly #port: WorkerPort;

  constructor(port: WorkerPort) {
    this.#port = port;
    port.onmessage = ({ data }) => {
      const pending = this.#pending.get(data.id);
      if (!pending) return;
      if (data.type === "progress" || data.type === "token") {
        pending.onProgress?.(data);
        return;
      }
      const { id, ...outcome } = data;
      this.#pending.delete(id);
      if (outcome.type === "failed") pending.reject(new WorkerError(outcome.name, outcome.message));
      else pending.resolve(outcome);
    };
    port.onerror = (event) => this.#abandon(event.message || "the worker failed");
  }

  /** A client on a new Web Worker running the engine. A worker loads once, so each load attempt
   * gets a new one, the old one terminated (docs/decisions/0052-only-find-slot-fallible.md). */
  static spawn(): EngineClient {
    const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    return new EngineClient(worker as unknown as WorkerPort);
  }

  /** Stops the worker, if the port is one: every job waiting, and every job sent after, rejects,
   * named `Worker`. */
  terminate(): void {
    this.#terminated = true;
    this.#port.terminate?.();
    this.#abandon("the worker was terminated");
  }

  /** No reply will come: every job waiting rejects, named `Worker`. */
  #abandon(message: string) {
    const error = new WorkerError("Worker", message);
    for (const pending of this.#pending.values()) pending.reject(error);
    this.#pending.clear();
  }

  #send<T extends Outcome["type"]>(job: Job, onProgress?: (reply: Progress) => void): Promise<Ended<T | "stopped">> {
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      if (this.#terminated) return reject(new WorkerError("Worker", "the worker was terminated"));
      this.#pending.set(id, { onProgress, resolve: resolve as (o: Outcome) => void, reject });
      this.#port.postMessage({ ...job, id });
    });
  }

  /** Loads the engine and the GGUF of `edition`, with the bytes so far. Once per worker (`spawn`). */
  load(job: Omit<Extract<Job, { type: "load" }>, "type">, onProgress?: (done: number, total: number) => void) {
    return this.#send<"loaded">({ type: "load", ...job }, steps(onProgress));
  }

  /** Opens the document at `address`, dropping the one open. */
  open(address: string) {
    return this.#send<"opened">({ type: "open", address });
  }

  /** Opens a random document, dropping the one open; `opened` gives its address. */
  random() {
    return this.#send<"opened">({ type: "random" });
  }

  /** Up to `count` more tokens of the open document, each to `onToken`. */
  next(count: number, onToken: (bytes: Uint8Array, bits: number) => void) {
    return this.#send<"paused" | "ended">({ type: "next", count }, (r) => r.type === "token" && onToken(r.bytes, r.bits));
  }

  /** `text`'s address, with the steps so far. The open document stays as it is. */
  find(text: string, onProgress?: (done: number, total: number) => void) {
    return this.#send<"found">({ type: "find", text }, steps(onProgress));
  }

  /** Cancels the running job and any queued: each ends `stopped`. */
  stop(): void {
    this.#port.postMessage({ type: "stop" });
  }
}
