// WASM outside the browser (Deno):
//   deno run --allow-read engine/web/run.js WASM GGUF fingerprint [STEPS]
//   deno run --allow-read engine/web/run.js WASM GGUF bench [DEPTH,...]
//   deno run --allow-read engine/web/run.js WASM GGUF prefill [DEPTH,...] [BATCH,...]
import { bench, benchPrefill, loadEngine } from "./likely.js";

const [wasm, gguf, cmd = "fingerprint", arg] = Deno.args;
// The GGUF streamed in from the file.
const load = async (maxCtx, batch) => {
  const [w, f] = await Promise.all([Deno.readFile(wasm), Deno.open(gguf)]);
  const e = await loadEngine(w, f.readable, (await f.stat()).size, maxCtx, batch);
  console.log(`SHA-256 ${e.sha256}`);
  return e;
};
if (cmd === "fingerprint") {
  const steps = Number(arg ?? 4096);
  const e = await load(steps);
  const t0 = performance.now();
  const fp = e.fingerprint(steps);
  console.log(`${e.simd ? "SIMD" : "scalar"}: ${steps} steps: fingerprint ${fp} ` +
    `(${((performance.now() - t0) / steps).toFixed(2)} ms/token, memory ${(e.memoryBytes() / 1e6).toFixed(1)} MB)`);
} else if (cmd === "bench") {
  const depths = (arg ?? "16,1024,4076").split(",").map(Number);
  const steps = 20;
  const e = await load(Math.max(...depths) + steps);
  console.log(`${e.simd ? "SIMD" : "scalar"}, 1 thread, memory ${(e.memoryBytes() / 1e6).toFixed(1)} MB`);
  await bench(e, depths, steps, () => performance.now(),
    (d, ms) => console.log(`  depth ${d}: ${ms.toFixed(2)} ms/token`));
} else if (cmd === "prefill") {
  const depths = (arg ?? "16,1024").split(",").map(Number);
  const batches = (Deno.args[4] ?? "1,2,4,8,16,32").split(",").map(Number);
  const steps = 128;
  const maxCtx = Math.max(...depths) + steps;
  const e = await load(maxCtx, Math.max(...batches));
  console.log(`${e.simd ? "SIMD" : "scalar"}, 1 thread, ${steps} tokens after each depth`);
  await benchPrefill(e, depths, batches, steps, () => performance.now(),
    (d, b, ms) => console.log(`  depth ${d}, batch ${b}: ${ms.toFixed(2)} ms/token`));
} else {
  console.error("commands: fingerprint [STEPS], bench [DEPTHS], prefill [DEPTHS] [BATCHES]");
  Deno.exit(1);
}
