// The dev engine's wasm-bindgen API in Node, on the tiny test model: the same golden fingerprints as
// the native and WASM tests (engine/testdata/golden.json), round trips, errors by name, and the
// streaming load's memory. Needs the dev engine built: `python ../tools/engine.py build`.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { beforeAll, describe, expect, it } from "vitest";
import type { Engine } from "./load";
import type { Model } from "./likely_wasm";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const tiny = new Uint8Array(readFileSync(`${root}engine/testdata/tiny.gguf`));
const golden = JSON.parse(readFileSync(`${root}engine/testdata/golden.json`, "utf8")) as {
  cap: number;
  documents: { address: string; tokens: number; end: "eot" | "cap"; fingerprint: string }[];
};
const TEXT = "The library holds every text there is, and each one has an address of its own.";

const hash = import.meta.env.VITE_DEV_ENGINE_HASH;
if (!hash) throw new Error("the dev engine isn't built: python tools/engine.py build");
const base = `${root}.cache/engine/dev/${hash}`;
/** Compiled once; each instance has its own memory. */
const module = new WebAssembly.Module(readFileSync(`${base}.wasm`));

/** A new instance of the dev engine: its glue imported afresh (`tag`), so each has its own memory. */
async function instance(tag: string): Promise<{ engine: Engine; memory: WebAssembly.Memory }> {
  const url = `${pathToFileURL(`${base}.js`).href}?${tag}`;
  const engine = (await import(/* @vite-ignore */ url)) as Engine;
  const { memory } = engine.initSync({ module });
  return { engine, memory };
}

/** `bytes` loaded `chunk` bytes at a time. */
function load(engine: Engine, bytes: Uint8Array, chunk: number) {
  const loader = new engine.Loader(bytes.length);
  for (let at = 0; at < bytes.length; at += chunk) loader.write(bytes.subarray(at, at + chunk));
  return loader.finish();
}

/** What `toThrow` matches: an error named `name`. */
const named = (name: string) => expect.objectContaining({ name });

describe("the engine in Node", () => {
  let engine: Engine;
  let model: Model;
  beforeAll(async () => {
    ({ engine } = await instance("api"));
    model = load(engine, tiny, 4096);
  });

  it("loads in any chunks, with the file's SHA-256", () => {
    const sha256 = createHash("sha256").update(tiny).digest("hex");
    for (const chunk of [tiny.length, 1000, 63]) {
      expect(load(engine, tiny, chunk).sha256(), `chunk ${chunk}`).toBe(sha256);
    }
  });

  it("decodes the golden documents", () => {
    const dec = model.decoder(golden.cap);
    expect(new Set(golden.documents.map((g) => g.end))).toEqual(new Set(["eot", "cap"]));
    for (const g of golden.documents) {
      dec.start(g.address);
      let n = 0;
      for (let t = dec.next(); t; t = dec.next()) {
        expect(t.bits).toBeGreaterThan(0);
        expect(Number.isFinite(t.bits)).toBe(true);
        n++;
      }
      expect(dec.next()).toBeUndefined();
      expect(dec.tokens(), g.address).toBe(g.tokens);
      expect(dec.end(), g.address).toBe(g.end);
      expect(n).toBe(g.tokens + (dec.end() === "eot" ? 1 : 0));
      expect(dec.fingerprint().toString(16).padStart(8, "0"), g.address).toBe(g.fingerprint);
    }
  });

  it("opens what find finds, and the shortest address opens the same", () => {
    const enc = model.encoder(golden.cap);
    const steps = enc.start(TEXT);
    expect([enc.done(), enc.steps()]).toEqual([0, steps]);
    let found;
    while (!(found = enc.step(5))) expect(enc.done()).toBeLessThan(steps);
    expect([enc.done(), enc.steps()]).toEqual([0, 0]);
    expect(found.dropped).toBe(false);

    const dec = model.decoder(golden.cap);
    const text = (address: string) => {
      dec.start(address);
      const bytes: number[] = [];
      for (let t = dec.next(); t; t = dec.next()) bytes.push(...t.bytes);
      return new TextDecoder().decode(new Uint8Array(bytes));
    };
    expect(text(found.address)).toBe(TEXT);
    expect(dec.tokens()).toBe(found.tokens);
    expect(dec.shortest()).toBe(found.address);
  });

  it("makes addresses from random bytes", () => {
    const bytes = crypto.getRandomValues(new Uint8Array(256));
    const address = engine.addressFromBytes(bytes);
    expect(address).toMatch(/^[0-9a-v]{1,410}$/);
    expect(engine.addressFromBytes(bytes)).toBe(address);
    expect(engine.CAP()).toBe(4096);
  });

  it("throws errors named by kind", () => {
    const short = new engine.Loader(4);
    short.write(new Uint8Array(3));
    expect(() => short.write(new Uint8Array(2))).toThrow(named("File"));
    expect(short.remaining()).toBe(1);
    expect(() => short.finish()).toThrow(named("File"));

    const notGguf = new engine.Loader(4);
    notGguf.write(new Uint8Array(4));
    expect(() => notGguf.finish()).toThrow(named("File"));

    expect(() => new engine.Loader(2 ** 32 - 1)).toThrow(named("Memory"));

    expect(() => model.decoder(0)).toThrow(named("Cap"));
    expect(() => model.decoder(1_000_000)).toThrow(named("Cap"));
    const dec = model.decoder(golden.cap);
    expect(() => dec.start("abc!")).toThrow(
      expect.objectContaining({ name: "Address", message: `"!" is not an address character (use 0-9, a-v)` }),
    );
    expect(() => model.encoder(golden.cap).start("x".repeat(1000))).toThrow(named("TooLong"));
  });
});

// The file is copied in a chunk at a time through a temporary allocation per chunk, which the
// allocator reuses: memory grows by the file and little more (docs/decisions/0050-load-write-chunks.md).
it("a load grows memory by the file and at most 2 MiB more", async () => {
  const { engine, memory } = await instance("memory");
  const len = 145 * 2 ** 20;
  const before = memory.buffer.byteLength;
  const loader = new engine.Loader(len);
  // Chunk sizes as browsers' fetch streams give them, and larger.
  const sizes = [16 << 10, 64 << 10, 1 << 20, 100_003];
  const chunk = new Uint8Array(1 << 20).fill(7);
  for (let i = 0; loader.remaining() > 0; i++) {
    loader.write(chunk.subarray(0, Math.min(sizes[i % sizes.length], loader.remaining())));
  }
  const grown = memory.buffer.byteLength - before;
  expect(grown).toBeGreaterThanOrEqual(len);
  expect(grown - len).toBeLessThanOrEqual(2 * 2 ** 20);
  loader.free();
});
