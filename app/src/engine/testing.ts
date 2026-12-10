// The dev engine, for the tests in Node, built by `python ../tools/engine.py build`; its tests skip
// without one (./fixtures.ts's withEngine).
import { readFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { withEngine as withBuild } from "./fixtures";
import type { Engine } from "./load";

const root = fileURLToPath(new URL("../../../", import.meta.url));

const hash = import.meta.env.VITE_DEV_ENGINE_HASH;
const base = `${root}.cache/engine/dev/${hash}`;

/** Whether the engine's tests run. */
export const withEngine = withBuild(hash);

let module: WebAssembly.Module | undefined;

/** A new instance of the dev engine: its glue imported afresh (`tag`), so each has its own memory. */
export async function instance(tag: string): Promise<{ engine: Engine; memory: WebAssembly.Memory }> {
  if (!hash) throw new Error("the dev engine isn't built: python tools/engine.py build");
  // Compiled once; each instance has its own memory.
  module ??= new WebAssembly.Module(readFileSync(`${base}.wasm`));
  const url = `${pathToFileURL(`${base}.js`).href}?${tag}`;
  const engine = (await import(/* @vite-ignore */ url)) as Engine;
  const { memory } = engine.initSync({ module });
  return { engine, memory };
}
