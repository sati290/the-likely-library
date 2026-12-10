// The Web Worker's side of the worker protocol (./protocol.ts), apart from the worker itself so
// that Node can test it over a MessageChannel. The worker holds one model and its two slots
// (docs/decisions/0049-find-slot-on-demand.md): the decoder made at load, find's encoder made on
// the first find and kept.
import type { Engine } from "./load";
import type { Decoder, Encoder, Model } from "./likely_wasm";
import type { Job, Outcome, Progress, Reply, Request } from "./protocol";

/** Where the worker talks: its own global scope, or a MessagePort in tests. */
export interface Port {
  postMessage(message: Reply, transfer: Transferable[]): void;
  onmessage: ((event: MessageEvent<Request>) => void) | null;
}

/** How the worker gets the engine and the files in R2 (`/w/` paths). */
export interface Sources {
  engine(edition: string, hash: string): Promise<Engine>;
  fetch(path: string): Promise<Response>;
}

/** Tokens coded per find step: the encoder's batch (docs/research/batched-prefill.md). */
const FIND_STEP = 16;

/** An error to reply with, named as the protocol says. */
class Failure extends Error {
  constructor(name: string, message: string) {
    super(message);
    this.name = name;
  }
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
        outcome = await run(job, progress);
      } catch (e) {
        const { name, message } = e instanceof Error ? e : new Error(String(e));
        outcome = { type: "failed", name, message };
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
      case "next":
        return next(job.count, progress);
      case "find":
        return find(job.text, progress);
    }
  }

  async function load(
    { edition, engine: hash, gguf, cap }: Extract<Job, { type: "load" }>,
    progress: (reply: Progress) => void,
  ): Promise<Outcome> {
    // An instance never loads twice (docs/decisions/0042-failed-load-new-instance.md).
    if (loading) throw new Failure("State", "this worker has loaded already");
    loading = true;
    const e = await sources.engine(edition, hash).catch((error: unknown) => {
      throw new Failure("Download", `the engine ${edition}/${hash}: ${String(error)}`);
    });
    const key = `${edition}/${gguf}.gguf`;
    const response = await sources.fetch(`/w/${key}`).catch((error: unknown) => {
      throw new Failure("Download", `${key}: ${String(error)}`);
    });
    const total = Number(response.headers.get("Content-Length"));
    if (!response.ok || !response.body || !total) {
      throw new Failure("Download", `${key}: ${response.status} ${response.statusText}`);
    }
    const loader = new e.Loader(total);
    const reader = response.body.getReader();
    // `finish` consumes the loader, after which `free` throws.
    let finishing = false;
    try {
      for (;;) {
        // Not `for await`: Safari's ReadableStream isn't async iterable.
        const chunk = await reader.read().catch((error: unknown) => {
          throw new Failure("Download", `${key}: ${String(error)}`);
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
        throw new Failure("File", `${key} has the SHA-256 ${sha256}`);
      }
      const d = m.decoder(cap ?? e.CAP());
      [engine, model, decoder] = [e, m, d];
      return { type: "loaded", sha256: gguf, cap: d.cap() };
    } finally {
      if (!finishing) loader.free();
    }
  }

  function loaded(): { engine: Engine; model: Model; decoder: Decoder } {
    if (!engine || !model || !decoder) throw new Failure("State", "no model loaded");
    return { engine, model, decoder };
  }

  async function open(address: string): Promise<Outcome> {
    loaded().decoder.start(address);
    opened = true;
    return { type: "opened" };
  }

  async function next(count: number, progress: (reply: Progress, transfer: Transferable[]) => void): Promise<Outcome> {
    const { decoder: d } = loaded();
    if (!opened) throw new Failure("State", "no document open");
    for (let i = 0; i < count && !d.end(); i++) {
      if (i > 0) await yieldTask();
      if (cancelled) return { type: "stopped" };
      const t = d.next();
      if (!t) break;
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
    encoder ??= m.encoder(d.cap());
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
