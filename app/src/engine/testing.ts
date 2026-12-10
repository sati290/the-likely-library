// The dev engine, for the tests in Node. Needs it built: `python ../tools/engine.py build`.
import { readFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import type { Engine } from "./load";

const root = fileURLToPath(new URL("../../../", import.meta.url));

const hash = import.meta.env.VITE_DEV_ENGINE_HASH;
if (!hash) throw new Error("the dev engine isn't built: python tools/engine.py build");
const base = `${root}.cache/engine/dev/${hash}`;
/** Compiled once; each instance has its own memory. */
const module = new WebAssembly.Module(readFileSync(`${base}.wasm`));

/** A new instance of the dev engine: its glue imported afresh (`tag`), so each has its own memory. */
export async function instance(tag: string): Promise<{ engine: Engine; memory: WebAssembly.Memory }> {
  const url = `${pathToFileURL(`${base}.js`).href}?${tag}`;
  const engine = (await import(/* @vite-ignore */ url)) as Engine;
  const { memory } = engine.initSync({ module });
  return { engine, memory };
}
