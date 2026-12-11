// The worker protocol in Node: ./serve.ts behind ./client.ts over a MessageChannel, on the dev
// engine and the tiny test model. The same golden fingerprints as the engine's own tests, a find
// that leaves the open document as it was, stop, and failures by name, out of memory and trapped.
import { afterEach, describe, expect, it } from "vitest";
import { EngineClient, type WorkerPort } from "./client";
import { WorkerError, type Outcome } from "./protocol";
import { serve, type Port } from "./serve";
import { chunked, golden, hex8, TEXT, tiny, tinySha256 as sha256 } from "./fixtures";
import type { Engine } from "./load";
import { instance, withEngine } from "./testing";
const LOAD = { edition: "test", engine: "dev", gguf: sha256, cap: golden.cap };

const ports: MessagePort[] = [];
afterEach(() => ports.splice(0).forEach((p) => p.close()));
/** Never reset: a tag used twice imports the same glue, and so the same instance. */
let instances = 0;
/** The paths the served workers asked to forget. */
const forgotten: string[] = [];
afterEach(() => void forgotten.splice(0));

/** A served worker on a new engine instance, its glue changed by `patch`; R2 holds the tiny model
 * at `test/<sha256>.gguf`, streamed in chunks of 10,000 bytes. */
async function worker(
  files: Record<string, Uint8Array> = { [`/w/test/${sha256}.gguf`]: tiny },
  patch: (engine: Engine) => void = () => {},
) {
  const { engine } = await instance(`serve${instances++}`);
  patch(engine);
  const { port1, port2 } = new MessageChannel();
  ports.push(port1, port2);
  serve(port2 as unknown as Port, {
    engine: async () => engine,
    fetch: async (path) => {
      const file = files[path];
      if (!file) return new Response(null, { status: 404, statusText: "Not Found" });
      return chunked(file);
    },
    forget: async (path) => void forgotten.push(path),
  });
  return new EngineClient(port1 as unknown as WorkerPort);
}

async function loaded(patch?: (engine: Engine) => void) {
  const client = await worker(undefined, patch);
  await client.load(LOAD);
  return client;
}

/** The open document's next `count` tokens, as bytes, and how the job ended. */
async function read(client: EngineClient, count: number) {
  const bytes: number[] = [];
  const outcome = await client.next(count, (b) => bytes.push(...b));
  return { bytes, outcome };
}

const named = (name: string) => expect.objectContaining({ name });

/** That `outcome` ends golden document `g`, with its fingerprint. */
function expectGolden(outcome: Outcome, g: (typeof golden.documents)[number]) {
  expect(outcome).toMatchObject({ type: "ended", end: g.end, tokens: g.tokens });
  if (outcome.type === "ended") expect(hex8(outcome.fingerprint), g.address).toBe(g.fingerprint);
}

describe.runIf(withEngine)("the worker protocol", () => {
  it("loads with progress in bytes, and checks the file's hash", async () => {
    const client = await worker();
    const progress: number[] = [];
    const outcome = await client.load(LOAD, (done, total) => {
      expect(total).toBe(tiny.length);
      progress.push(done);
    });
    expect(outcome).toEqual({ type: "loaded", sha256, cap: golden.cap });
    expect(progress.length).toBe(Math.ceil(tiny.length / 10_000));
    expect(progress.at(-1)).toBe(tiny.length);
  });

  it("decodes the golden documents, a page at a time", async () => {
    const client = await loaded();
    for (const g of golden.documents) {
      await client.open(g.address);
      let outcome;
      let tokens = 0;
      do {
        outcome = await client.next(50, (_, bits) => {
          expect(bits).toBeGreaterThan(0);
          tokens++;
        });
        if (outcome.type === "paused") expect(outcome.tokens).toBe(tokens);
      } while (outcome.type === "paused");
      expectGolden(outcome, g);
      // An ended document ends again, with no tokens.
      expect(await read(client, 10)).toEqual({ bytes: [], outcome });
    }
  });

  it("finds a text without disturbing the open document, and opens what it found", async () => {
    const client = await loaded();
    const g = golden.documents[0];
    await client.open(g.address);
    await read(client, 20);

    const progress: number[] = [];
    const found = await client.find(TEXT, (done) => progress.push(done));
    expect(found).toMatchObject({ type: "found", dropped: false });
    expect(progress.length).toBeGreaterThan(0);

    expectGolden((await read(client, golden.cap)).outcome, g);

    if (found.type !== "found") throw new Error("not found");
    await client.open(found.address);
    const { bytes, outcome } = await read(client, golden.cap);
    expect(new TextDecoder().decode(new Uint8Array(bytes))).toBe(TEXT);
    expect(outcome).toMatchObject({ type: "ended", end: "eot", tokens: found.tokens, shortest: found.address });
  });

  it("opens a random document, at an address of 2,048 random bits", async () => {
    const client = await loaded();
    const opened = await client.random();
    expect(opened).toMatchObject({ type: "opened", address: expect.stringMatching(/^[0-9a-v]{1,410}$/) });
    if (opened.type !== "opened") throw new Error("not opened");
    const { bytes } = await read(client, 20);
    // The same document as opening its address.
    expect(await client.open(opened.address)).toEqual(opened);
    expect((await read(client, 20)).bytes).toEqual(bytes);
    expect(await client.random()).not.toEqual(opened);
  });

  it("stops the running job and the queued ones", async () => {
    const client = await loaded();
    const g = golden.documents[1];
    await client.open(g.address);
    let tokens = 0;
    const running = client.next(golden.cap, () => {
      if (++tokens === 3) client.stop();
    });
    const queued = client.find(TEXT);
    expect(await running).toEqual({ type: "stopped" });
    expect(await queued).toEqual({ type: "stopped" });
    expect(tokens).toBeLessThan(golden.cap);

    // The document goes on where it stopped.
    expectGolden((await read(client, golden.cap)).outcome, g);

    const find = client.find(TEXT, () => client.stop());
    expect(await find).toEqual({ type: "stopped" });
    expect(await client.find(TEXT)).toMatchObject({ type: "found" });
  });

  it("fails by name", async () => {
    const fresh = await worker();
    await expect(fresh.open("abc")).rejects.toThrow(named("State"));
    await expect(fresh.random()).rejects.toThrow(named("State"));
    await expect(fresh.load({ ...LOAD, gguf: "0".repeat(64) })).rejects.toThrow(named("Download"));
    // A worker never loads twice (docs/decisions/0052-only-find-slot-fallible.md).
    await expect(fresh.load(LOAD)).rejects.toThrow(named("State"));

    const renamed = await worker({ [`/w/test/${"0".repeat(64)}.gguf`]: tiny });
    await expect(renamed.load({ ...LOAD, gguf: "0".repeat(64) })).rejects.toThrow(
      expect.objectContaining({ name: "File", message: expect.stringContaining(sha256) }),
    );
    // Only a file that failed as `File` is forgotten, so a retry downloads it again.
    expect(forgotten).toEqual([`/w/test/${"0".repeat(64)}.gguf`]);

    const client = await loaded();
    await expect(client.next(1, () => {})).rejects.toThrow(named("State"));
    await expect(client.open("abc!")).rejects.toThrow(named("Address"));
    await expect(client.find("x".repeat(1000))).rejects.toThrow(named("TooLong"));
  });

  it("fails a find short of memory, and every find after it, keeping the open document", async () => {
    let tries = 0;
    const client = await loaded((engine) => {
      engine.Model.prototype.encoder = () => {
        tries++;
        throw new WorkerError("Memory", "not enough memory for a decoder or an encoder");
      };
    });
    const g = golden.documents[0];
    await client.open(g.address);
    await read(client, 20);
    await expect(client.find(TEXT)).rejects.toThrow(named("Memory"));
    await expect(client.find(TEXT)).rejects.toThrow(named("Memory"));
    expect(tries).toBe(1);
    expectGolden((await read(client, golden.cap)).outcome, g);
  });

  it.each([
    ["a trap", () => new WebAssembly.RuntimeError("unreachable")],
    ["a stack overflow (Chrome, Safari)", () => new RangeError("Maximum call stack size exceeded")],
    ["a stack overflow (Firefox)", () => Object.assign(new Error("too much recursion"), { name: "InternalError" })],
  ])("fails every job after %s", async (_, thrown) => {
    const client = await loaded((engine) => {
      engine.Decoder.prototype.next = () => {
        throw thrown();
      };
    });
    await client.open(golden.documents[0].address);
    await expect(client.next(1, () => {})).rejects.toThrow(named("Trap"));
    await expect(client.open(golden.documents[1].address)).rejects.toThrow(named("Trap"));
    await expect(client.find(TEXT)).rejects.toThrow(named("Trap"));
  });
});
