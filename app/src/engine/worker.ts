// The Web Worker that runs the engine, off the UI thread: the worker protocol (./protocol.ts),
// served by ./serve.ts, with the engine and the files from R2 on this origin, the GGUF kept in the
// Cache API (./cache.ts).
import { cached } from "./cache";
import { loadEngine } from "./load";
import { serve, type Port } from "./serve";

serve(self as unknown as Port, { engine: loadEngine, ...cached((path) => fetch(path)) });
