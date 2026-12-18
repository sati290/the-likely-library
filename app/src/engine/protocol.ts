// The worker protocol between the app and the Web Worker that runs the engine
// (docs/architecture.md#contracts, docs/decisions/0051-worker-protocol.md). Every request but
// `stop` carries an `id`; its replies carry the same `id` and end with exactly one terminal reply.
// Jobs run one at a time, in the order sent; `stop` cancels the running one and any queued.
import type { End } from "./likely_wasm";

/** A job for the worker. */
export type Job =
  /** Imports the engine build `engine` and streams in the GGUF `gguf`, both of `edition` in R2;
   * checks the file's SHA-256 and makes the decoder. `cap` is for tests on the tiny model: the
   * edition's cap otherwise. Progress in bytes. Once per worker. */
  | { type: "load"; edition: string; engine: string; gguf: string; cap?: number }
  /** Starts the document at `address`, dropping the open one. */
  | { type: "open"; address: string }
  /** Starts a random document, dropping the open one: the address of 2,048 random bits
   * (docs/decisions/0056-random-job.md). */
  | { type: "random" }
  /** Decodes up to `count` more tokens of the open document, one `token` reply each. */
  | { type: "next"; count: number }
  /** Finds `text`'s address, in find's own slot: the open document stays as it is. Progress in
   * steps. */
  | { type: "find"; text: string };

export type Request = (Job & { id: number }) | { type: "stop" };

/** A reply along the way: not the end of the job. */
export type Progress =
  | { type: "progress"; done: number; total: number }
  /** A decoded token: its bytes (maybe part of a UTF-8 character; none for end-of-text) and its
   * cost in bits, for display only. */
  | { type: "token"; bytes: Uint8Array; bits: number };

/** How a job ended. */
export type Outcome =
  | { type: "loaded"; sha256: string; cap: number }
  /** The document at `address` is open: the job's, or the random one's. */
  | { type: "opened"; address: string }
  /** `count` tokens decoded, and the document goes on. */
  | { type: "paused"; tokens: number }
  /** The document has ended (its last token was the job's last `token`); `used`, the leading bits
   * of its address that decide it. */
  | { type: "ended"; end: End; tokens: number; shortest: string; used: number; fingerprint: number }
  | { type: "found"; address: string; tokens: number; dropped: boolean }
  | { type: "stopped" }
  /** `name` is the engine's error name (`File`, `Address`, `Unsupported`, `Cap`, `TooLong`,
   * `Memory`), `Download` for a failed fetch, `State` for a request out of order, or `Trap` for
   * every job from a trap on (docs/decisions/0052-only-find-slot-fallible.md). The client adds
   * `Worker`, for a worker that failed outside any job or was terminated. */
  | { type: "failed"; name: string; message: string };

export type Reply = (Progress | Outcome) & { id: number };

/** `thrown` as an `Error`, for its name and message. */
export const errorOf = (thrown: unknown): Error => (thrown instanceof Error ? thrown : new Error(String(thrown)));

/** A coder fingerprint, as 8 hex digits, as golden.json writes it. */
export const hex8 = (fingerprint: number): string => fingerprint.toString(16).padStart(8, "0");

/** A failed job, named as `failed` says: thrown in the worker, rejected with in the app. */
export class WorkerError extends Error {
  constructor(name: string, message: string) {
    super(message);
    this.name = name;
  }
}
