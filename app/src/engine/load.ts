// An edition's engine: its wasm-bindgen glue and `.wasm`, from R2 under /w/, imported at runtime
// rather than bundled, so an app deploy never changes an edition's engine
// (docs/decisions/0047-engine-wasm-and-glue-per-edition.md).

/** The glue's module, typed by the `.d.ts` wasm-bindgen wrote with it (tools/engine.py). */
export type Engine = typeof import("./likely_wasm");

/** An edition's engine files: R2 keys, as `tools/engine.py` names them. */
export interface EngineKeys {
  wasm: string;
  glue: string;
}

/** The `/w/` path of an R2 key. */
export const r2Path = (key: string): string => `/w/${key.split("/").map(encodeURIComponent).join("/")}`;

/** Imports the engine's glue and instantiates its `.wasm`, fetched alongside. */
export async function loadEngine(keys: EngineKeys): Promise<Engine> {
  // Both at once; awaited together, so a failed import doesn't leave the fetch's rejection unhandled.
  const [engine, wasm] = await Promise.all([
    import(/* @vite-ignore */ r2Path(keys.glue)) as Promise<Engine>,
    fetch(r2Path(keys.wasm)),
  ]);
  await engine.default({ module_or_path: wasm });
  return engine;
}
