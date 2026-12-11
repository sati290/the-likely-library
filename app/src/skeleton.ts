// The skeleton page (skeleton.html): cross-origin isolation, the build's edition (virtual:edition,
// edition.ts) in the engine's Web Worker, driven by hand (and by e2e/skeleton.spec.ts) until the
// app (main.ts) opens and finds; and a probe of R2 under /w/.
import edition from "virtual:edition";
import { EngineClient } from "./engine/client";
import { ggufKey, r2Path } from "./engine/load";

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
/** A submitted form's field. */
const field = (event: Event, name: string) => String(new FormData(event.target as HTMLFormElement).get(name));

byId<HTMLOutputElement>("isolated").value = String(self.crossOriginIsolated);

byId<HTMLOutputElement>("engine").value = edition.engine
  ? `${edition.name}/${edition.engine}`
  : "not built: python tools/engine.py build";
// The edition's GGUF, unless the tests load another (the tiny model, as a dev GGUF).
byId<HTMLFormElement>("load").querySelector("input")!.value = edition.gguf;
byId<HTMLFormElement>("probe").querySelector("input")!.value = ggufKey(edition.name, edition.gguf);

const status = byId<HTMLOutputElement>("status");
const text = byId("text");
const show = (s: string) => (status.value = s);
const failed = (error: unknown) => show(`failed: ${error instanceof Error ? `${error.name}: ${error.message}` : String(error)}`);

let client = EngineClient.spawn();
/** `failed`, unless a load has replaced `from` since: its jobs reject as terminated. */
const failedOn = (from: EngineClient, error: unknown) => from === client && failed(error);

byId<HTMLFormElement>("load").addEventListener("submit", async (event) => {
  event.preventDefault();
  const progress = byId<HTMLProgressElement>("progress");
  const cap = Number(field(event, "cap")) || undefined;
  client.terminate();
  client = EngineClient.spawn();
  show("loading");
  try {
    const loaded = await client.load(
      { edition: edition.name, engine: edition.engine, gguf: field(event, "gguf"), cap },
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
  const from = client;
  try {
    const outcome = await from.next(256, (bytes) => text.append(utf8.decode(bytes, { stream: true })));
    if (outcome.type === "ended") {
      text.append(utf8.decode());
      const fingerprint = outcome.fingerprint.toString(16).padStart(8, "0");
      show(`ended ${outcome.end}, ${outcome.tokens} tokens, fingerprint ${fingerprint}, shortest ${outcome.shortest}`);
    } else {
      show(outcome.type === "paused" ? `paused, ${outcome.tokens} tokens` : outcome.type);
    }
  } catch (error) {
    failedOn(from, error);
  }
}

byId<HTMLFormElement>("open").addEventListener("submit", async (event) => {
  event.preventDefault();
  const from = client;
  try {
    await from.open(field(event, "address"));
  } catch (error) {
    return failedOn(from, error);
  }
  if (from !== client) return;
  utf8 = new TextDecoder();
  text.textContent = "";
  await next();
});
byId("next").addEventListener("click", next);
byId("stop").addEventListener("click", () => client.stop());

byId<HTMLFormElement>("find").addEventListener("submit", async (event) => {
  event.preventDefault();
  const from = client;
  try {
    const found = await from.find(field(event, "text"), (done, total) =>
      show(`finding, step ${done} of ${total}`),
    );
    if (found.type !== "found") return show(found.type);
    byId<HTMLInputElement>("open").querySelector("input")!.value = found.address;
    show(`found, ${found.tokens} tokens${found.dropped ? ", bytes dropped" : ""}: ${found.address}`);
  } catch (error) {
    failedOn(from, error);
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
