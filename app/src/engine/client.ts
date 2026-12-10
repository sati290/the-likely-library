// The app's side of the worker protocol (./protocol.ts): each job as a promise of how it ended,
// with its progress and tokens passed to a callback. Nothing here waits on the engine.
import type { Job, Outcome, Progress, Reply, Request } from "./protocol";

/** Where the client talks: a Worker, or a MessagePort in tests. */
export interface WorkerPort {
  postMessage(message: Request): void;
  onmessage: ((event: MessageEvent<Reply>) => void) | null;
}

/** A job that failed, named as the protocol says (`File`, `Download`, `State`, ...). */
export class WorkerError extends Error {
  constructor(name: string, message: string) {
    super(message);
    this.name = name;
  }
}

type Ended<T extends Outcome["type"]> = Extract<Outcome, { type: T }>;
type Pending = { onProgress?: (reply: Progress) => void; resolve: (o: Outcome) => void; reject: (e: Error) => void };

export class EngineClient {
  #next = 0;
  #pending = new Map<number, Pending>();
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
  }

  #send<T extends Outcome["type"]>(job: Job, onProgress?: (reply: Progress) => void): Promise<Ended<T | "stopped">> {
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { onProgress, resolve: resolve as (o: Outcome) => void, reject });
      this.#port.postMessage({ ...job, id });
    });
  }

  /** Loads the engine and the GGUF of `edition`, with the bytes so far. Once per worker: after a
   * failed load, make a new worker (docs/decisions/0042-failed-load-new-instance.md). */
  load(job: Omit<Extract<Job, { type: "load" }>, "type">, onProgress?: (done: number, total: number) => void) {
    return this.#send<"loaded">({ type: "load", ...job }, (r) => r.type === "progress" && onProgress?.(r.done, r.total));
  }

  /** Opens the document at `address`, dropping the one open. */
  open(address: string) {
    return this.#send<"opened">({ type: "open", address });
  }

  /** Up to `count` more tokens of the open document, each to `onToken`. */
  next(count: number, onToken: (bytes: Uint8Array, bits: number) => void) {
    return this.#send<"paused" | "ended">({ type: "next", count }, (r) => r.type === "token" && onToken(r.bytes, r.bits));
  }

  /** `text`'s address, with the steps so far. The open document stays as it is. */
  find(text: string, onProgress?: (done: number, total: number) => void) {
    return this.#send<"found">({ type: "find", text }, (r) => r.type === "progress" && onProgress?.(r.done, r.total));
  }

  /** Cancels the running job and any queued: each ends `stopped`. */
  stop(): void {
    this.#port.postMessage({ type: "stop" });
  }
}
