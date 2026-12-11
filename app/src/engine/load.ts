// An edition's engine: one build's `.wasm` and its wasm-bindgen glue, both named by the `.wasm`'s
// SHA-256, from R2 under /w/, imported at runtime rather than bundled, so an app deploy never
// changes an edition's engine (docs/decisions/0047-engine-wasm-and-glue-per-edition.md).

/** The glue's module, typed by the `.d.ts` wasm-bindgen wrote with it (tools/engine.py). */
export type Engine = typeof import("./likely_wasm");

/** The R2 key of an edition's GGUF, by its SHA-256. */
export const ggufKey = (edition: string, gguf: string): string => `${edition}/${gguf}.gguf`;

/** The `/w/` path of an R2 key. */
export const r2Path = (key: string): string => `/w/${key.split("/").map(encodeURIComponent).join("/")}`;

/** Imports an edition's engine, the build named `hash`, and instantiates its `.wasm`. */
export async function loadEngine(edition: string, hash: string): Promise<Engine> {
  const key = `${edition}/${hash}`;
  // Both at once; awaited together, so a failed import doesn't leave the fetch's rejection unhandled.
  const [engine, wasm] = await Promise.all([
    import(/* @vite-ignore */ r2Path(`${key}.js`)) as Promise<Engine>,
    fetch(r2Path(`${key}.wasm`)),
  ]);
  await engine.default({ module_or_path: wasm });
  return engine;
}
