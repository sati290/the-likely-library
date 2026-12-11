// The Web Worker's side of the worker protocol (./protocol.ts), apart from the worker itself so
// that Node can test it over a MessageChannel. The worker holds one model and its two slots
// (docs/decisions/0049-find-slot-on-demand.md): the decoder made at load, find's encoder made on
// the first find and kept. Only find's slot may fail for want of memory and leave the worker
// working; a trap anywhere else kills it (docs/decisions/0052-only-find-slot-fallible.md).
import { ggufKey, r2Path, type Engine } from "./load";
import type { Decoder, Encoder, Loader, Model } from "./likely_wasm";
import { WorkerError, type Job, type Outcome, type Progress, type Reply, type Request } from "./protocol";

/** Where the worker talks: its own global scope, or a MessagePort in tests. */
export interface Port {
  postMessage(message: Reply, transfer: Transferable[]): void;
  onmessage: ((event: MessageEvent<Request>) => void) | null;
}

/** How the worker gets the engine and the files in R2 (`/w/` paths). */
export interface Sources {
  engine(edition: string, hash: string): Promise<Engine>;
  fetch(path: string): Promise<Response>;
  /** Drops any copy of `path` kept for later fetches: the file failed to load as `File`. */
  forget(path: string): Promise<void>;
}

/** Tokens coded per find step: the encoder's batch (docs/research/batched-prefill.md). */
const FIND_STEP = 16;

/** Random bytes in a random document's address: 2,048 bits, 410 base32 characters
 * (docs/decisions/0056-random-job.md). */
const RANDOM_BYTES = 256;

/** Whether `e` leaves the engine's instance unusable: a trap (`WebAssembly.RuntimeError`: an abort,
 * say a failed allocation outside find's slot), or a stack overflow, which leaves the instance's
 * stack pointer wherever it was (a `RangeError` in Chrome and Safari, an `InternalError` in
 * Firefox). A `RangeError` from the worker's own code counts too: a restart is safe either way. */
function trapped(e: Error): boolean {
  return e instanceof WebAssembly.RuntimeError || e instanceof RangeError || e.name === "InternalError";
}

/** Lets messages in, so a `stop` is seen between tokens: a task of its own, which a MessageChannel
 * gives without setTimeout's clamp. */
function yieldTask(): Promise<void> {
  return new Promise((resolve) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      port1.close();
      resolve();
    };
    port2.postMessage(null);
  });
}

/** Serves the worker protocol on `port`. */
export function serve(port: Port, sources: Sources): void {
  let engine: Engine | undefined;
  let model: Model | undefined;
  let decoder: Decoder | undefined;
  let encoder: Encoder | undefined;
  /** Why find's slot couldn't be made: memory never shrinks, so every later find fails the same. */
  let noEncoder: unknown;
  /** The trap that killed the engine: every job after it fails as `Trap`. */
  let trap: WorkerError | undefined;
  let loading = false;
  let opened = false;

  const queue: (Job & { id: number })[] = [];
  let running = false;
  let cancelled = false;

  port.onmessage = ({ data }) => {
    if (data.type === "stop") {
      for (const { id } of queue.splice(0)) port.postMessage({ id, type: "stopped" }, []);
      cancelled = running;
      return;
    }
    queue.push(data);
    if (!running) void drain();
  };

  async function drain() {
    running = true;
    for (let job = queue.shift(); job; job = queue.shift()) {
      cancelled = false;
      const { id } = job;
      const progress = (reply: Progress, transfer: Transferable[] = []) =>
        port.postMessage({ ...reply, id }, transfer);
      let outcome: Outcome;
      try {
        if (trap) throw trap;
        outcome = await run(job, progress);
      } catch (thrown) {
        let e = thrown instanceof Error ? thrown : new Error(String(thrown));
        if (trapped(e)) e = trap = new WorkerError("Trap", `the engine trapped: ${e.name}: ${e.message}`);
        outcome = { type: "failed", name: e.name, message: e.message };
      }
      port.postMessage({ ...outcome, id }, []);
    }
    running = false;
  }

  function run(job: Job, progress: (reply: Progress, transfer?: Transferable[]) => void) {
    switch (job.type) {
      case "load":
        return load(job, progress);
      case "open":
        return open(job.address);
      case "random":
        return open(loaded().engine.addressFromBytes(crypto.getRandomValues(new Uint8Array(RANDOM_BYTES))));
      case "next":
        return next(job.count, progress);
      case "find":
        return find(job.text, progress);
    }
  }

  async function load(job: Extract<Job, { type: "load" }>, progress: (reply: Progress) => void): Promise<Outcome> {
    // An instance never loads twice (docs/decisions/0052-only-find-slot-fallible.md).
    if (loading) throw new WorkerError("State", "this worker has tried a load already");
    loading = true;
    const key = ggufKey(job.edition, job.gguf);
    try {
      return await loadFile(job, key, progress);
    } catch (error) {
      // A kept copy would fail the same way again: the retry downloads it afresh.
      if (error instanceof Error && error.name === "File") await sources.forget(r2Path(key));
      throw error;
    }
  }

  async function loadFile(
    { edition, engine: hash, gguf, cap }: Extract<Job, { type: "load" }>,
    key: string,
    progress: (reply: Progress) => void,
  ): Promise<Outcome> {
    const download = sources.fetch(r2Path(key)).catch((error: unknown) => {
      throw new WorkerError("Download", `${key}: ${String(error)}`);
    });
    // Both at once: the engine is small next to the GGUF. A failed engine stops the download.
    const [e, response] = await Promise.all([
      sources.engine(edition, hash).catch((error: unknown) => {
        void download.then((r) => r.body?.cancel(), () => {});
        throw new WorkerError("Download", `the engine ${edition}/${hash}: ${String(error)}`);
      }),
      download,
    ]);
    const total = Number(response.headers.get("Content-Length"));
    if (!response.ok || !response.body || !total) {
      void response.body?.cancel();
      throw new WorkerError("Download", `${key}: ${response.status} ${response.statusText}`);
    }
    const reader = response.body.getReader();
    /** Stops the download on a failure: left unread, a download kept in the Cache API (./cache.ts)
     * never ends, nor does `forget`'s wait for it. */
    const abandon = () => void reader.cancel().catch(() => {});
    let loader: Loader;
    try {
      loader = new e.Loader(total);
    } catch (error) {
      abandon();
      throw error;
    }
    // `finish` consumes the loader, after which `free` throws.
    let finishing = false;
    try {
      for (;;) {
        // Not `for await`: Safari's ReadableStream isn't async iterable.
        const chunk = await reader.read().catch((error: unknown) => {
          throw new WorkerError("Download", `${key}: ${String(error)}`);
        });
        if (chunk.done) break;
        if (cancelled) {
          void reader.cancel();
          return { type: "stopped" };
        }
        loader.write(chunk.value);
        progress({ type: "progress", done: total - loader.remaining(), total });
      }
      finishing = true;
      const m = loader.finish();
      if (m.sha256() !== gguf) {
        const sha256 = m.sha256();
        m.free();
        throw new WorkerError("File", `${key} has the SHA-256 ${sha256}`);
      }
      let d: Decoder;
      try {
        d = m.decoder(cap ?? e.CAP());
      } catch (error) {
        freeAfter(m);
        throw error;
      }
      [engine, model, decoder] = [e, m, d];
      return { type: "loaded", sha256: gguf, cap: d.cap() };
    } finally {
      if (!finishing) {
        freeAfter(loader);
        abandon();
      }
    }
  }

  /** Frees `value` on the way out of a failure: after a trap mid-call the glue still counts the
   * value borrowed, and `free` throws its own error, which would hide the trap's. */
  function freeAfter(value: { free(): void }) {
    try {
      value.free();
    } catch {
      // The failure under way is the one to report.
    }
  }

  function loaded(): { engine: Engine; model: Model; decoder: Decoder } {
    if (!engine || !model || !decoder) throw new WorkerError("State", "no model loaded");
    return { engine, model, decoder };
  }

  async function open(address: string): Promise<Outcome> {
    loaded().decoder.start(address);
    opened = true;
    return { type: "opened", address };
  }

  async function next(count: number, progress: (reply: Progress, transfer: Transferable[]) => void): Promise<Outcome> {
    const { decoder: d } = loaded();
    if (!opened) throw new WorkerError("State", "no document open");
    for (let i = 0; i < count && !d.end(); i++) {
      if (i > 0) await yieldTask();
      if (cancelled) return { type: "stopped" };
      // A document is open and hasn't ended, so there is a next token.
      const t = d.next()!;
      const { bytes, bits } = t;
      t.free();
      progress({ type: "token", bytes, bits }, [bytes.buffer as ArrayBuffer]);
    }
    const end = d.end();
    if (!end) return { type: "paused", tokens: d.tokens() };
    return { type: "ended", end, tokens: d.tokens(), shortest: d.shortest()!, fingerprint: d.fingerprint() };
  }

  async function find(text: string, progress: (reply: Progress) => void): Promise<Outcome> {
    const { model: m, decoder: d } = loaded();
    if (noEncoder) throw noEncoder;
    try {
      encoder ??= m.encoder(d.cap());
    } catch (error) {
      // `Memory`: the decoder took the same cap, and a trap is `drain`'s.
      noEncoder = error;
      throw error;
    }
    const total = encoder.start(text);
    for (;;) {
      await yieldTask();
      if (cancelled) return { type: "stopped" };
      const found = encoder.step(FIND_STEP);
      if (found) {
        const { address, tokens, dropped } = found;
        found.free();
        return { type: "found", address, tokens, dropped };
      }
      progress({ type: "progress", done: encoder.done(), total });
    }
  }
}
