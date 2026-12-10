// A skeleton page: cross-origin isolation, the dev edition's engine in its Web Worker, driven by
// hand (and by e2e/), and a probe of R2 under /w/.
import { EngineClient, type WorkerPort } from "./engine/client";
import { r2Path } from "./engine/load";

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
/** A submitted form's field. */
const field = (event: Event, name: string) => String(new FormData(event.target as HTMLFormElement).get(name));

byId<HTMLOutputElement>("isolated").value = String(self.crossOriginIsolated);

const devEngine = import.meta.env.VITE_DEV_ENGINE_HASH;
byId<HTMLOutputElement>("engine").value = devEngine ? `dev/${devEngine}` : "not built: python tools/engine.py build";

const status = byId<HTMLOutputElement>("status");
const text = byId("text");
const show = (s: string) => (status.value = s);
const failed = (error: unknown) => show(`failed: ${error instanceof Error ? `${error.name}: ${error.message}` : String(error)}`);

/** A new worker and its client: a worker loads once, so each load after the first gets its own
 * (docs/decisions/0042-failed-load-new-instance.md). */
function newWorker() {
  const w = new Worker(new URL("./engine/worker.ts", import.meta.url), { type: "module" });
  return { worker: w, client: new EngineClient(w as unknown as WorkerPort) };
}
let { worker, client } = newWorker();
let loadTried = false;

byId<HTMLFormElement>("load").addEventListener("submit", async (event) => {
  event.preventDefault();
  const progress = byId<HTMLProgressElement>("progress");
  const cap = Number(field(event, "cap")) || undefined;
  if (loadTried) {
    worker.terminate();
    ({ worker, client } = newWorker());
  }
  loadTried = true;
  show("loading");
  try {
    const loaded = await client.load(
      { edition: "dev", engine: devEngine ?? "", gguf: field(event, "gguf"), cap },
      (done, total) => {
        progress.max = total;
        progress.value = done;
      },
    );
    show(loaded.type === "loaded" ? `loaded, cap ${loaded.cap} tokens` : loaded.type);
  } catch (error) {
    failed(error);
  }
});

/** The open document's bytes as text, a token at a time: a token can hold part of a character. */
let utf8 = new TextDecoder();

async function next() {
  show("decoding");
  try {
    const outcome = await client.next(256, (bytes) => text.append(utf8.decode(bytes, { stream: true })));
    if (outcome.type === "ended") {
      text.append(utf8.decode());
      const fingerprint = outcome.fingerprint.toString(16).padStart(8, "0");
      show(`ended ${outcome.end}, ${outcome.tokens} tokens, fingerprint ${fingerprint}, shortest ${outcome.shortest}`);
    } else {
      show(outcome.type === "paused" ? `paused, ${outcome.tokens} tokens` : outcome.type);
    }
  } catch (error) {
    failed(error);
  }
}

byId<HTMLFormElement>("open").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    await client.open(field(event, "address"));
  } catch (error) {
    return failed(error);
  }
  utf8 = new TextDecoder();
  text.textContent = "";
  await next();
});
byId("next").addEventListener("click", next);
byId("stop").addEventListener("click", () => client.stop());

byId<HTMLFormElement>("find").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    const found = await client.find(field(event, "text"), (done, total) =>
      show(`finding, step ${done} of ${total}`),
    );
    if (found.type !== "found") return show(found.type);
    byId<HTMLInputElement>("open").querySelector("input")!.value = found.address;
    show(`found, ${found.tokens} tokens${found.dropped ? ", bytes dropped" : ""}: ${found.address}`);
  } catch (error) {
    failed(error);
  }
});

byId<HTMLFormElement>("probe").addEventListener("submit", async (event) => {
  event.preventDefault();
  const key = field(event, "key");
  const result = byId("result");
  try {
    const response = await fetch(r2Path(key), { headers: { Range: "bytes=0-3" } });
    const bytes = new Uint8Array(await response.arrayBuffer());
    result.textContent = [
      `${response.status} ${response.statusText}`,
      ...[...response.headers].map(([name, value]) => `${name}: ${value}`),
      "",
      `bytes: ${JSON.stringify(new TextDecoder().decode(bytes))}`,
    ].join("\n");
  } catch (error) {
    result.textContent = `failed: ${String(error)}`;
  }
});
