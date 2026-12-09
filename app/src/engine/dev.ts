// The dev edition's engine: the keys tools/engine.py writes to .cache/engine/dev.json, imported so
// that `vite dev` picks up a rebuild. A glob, so a missing file (not built yet) gives null, not a
// build error.
import type { EngineKeys } from "./load";

const found = import.meta.glob<EngineKeys>("../../../.cache/engine/dev.json", {
  eager: true,
  import: "default",
});

export const DEV_ENGINE: EngineKeys | null = Object.values(found)[0] ?? null;
