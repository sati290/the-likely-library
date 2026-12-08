// The spike's WASM engine from JS: shared by the bench page and the Deno runner. Raw exports
// (likely-wasm); Phase 3 replaces this with wasm-bindgen and a worker.

export async function loadEngine(wasmBytes, gguf, maxCtx) {
  const { instance } = await WebAssembly.instantiate(wasmBytes, {});
  const x = instance.exports;
  const ptr = x.alloc(gguf.byteLength);
  new Uint8Array(x.memory.buffer, ptr, gguf.byteLength).set(new Uint8Array(gguf));
  const r = x.load(ptr, gguf.byteLength, maxCtx);
  if (r !== 0) throw new Error(r === 1 ? "not a GGUF file" : "a model this engine can't run");
  const vocab = x.vocab();
  return {
    simd: x.simd() === 1,
    vocab,
    memoryBytes: () => x.memory.buffer.byteLength,
    reset: () => x.reset(),
    step: (t) => new Float32Array(x.memory.buffer, x.step(t), vocab),
    fingerprint: (steps) => (x.fingerprint(steps) >>> 0).toString(16).padStart(8, "0"),
    // n tokens in batches of `batch` (1 to 32) on a second, batched state; from 0 if `reset`.
    prefill: (reset, n, batch) => {
      if (x.prefill(reset ? 1 : 0, n, batch) !== 0) throw new Error("bad batch or full cache");
    },
  };
}

// ms/token of the batched prefill: at each depth (filled in batches of 32), `steps` tokens in
// batches of each size in `batches`.
export async function benchPrefill(engine, depths, batches, steps, now, report) {
  for (const depth of depths) {
    for (const batch of batches) {
      engine.prefill(true, depth, 32);
      const t0 = now();
      engine.prefill(false, steps, batch);
      const ms = (now() - t0) / steps;
      if (report) await report(depth, batch, ms);
    }
  }
}

// ms/token over `steps` single-token steps starting at each depth (ascending, all < maxCtx), one
// document: fill to the depth, time, carry on. Tokens don't matter for speed.
export async function bench(engine, depths, steps, now, report) {
  engine.reset();
  let pos = 0, t = 1;
  const out = [];
  for (const depth of depths) {
    while (pos < depth) { engine.step(t); t = (t % 1000) + 1; pos++; }
    const t0 = now();
    for (let i = 0; i < steps; i++) { engine.step(t); t = (t % 1000) + 1; pos++; }
    const ms = (now() - t0) / steps;
    out.push({ depth, ms });
    if (report) await report(depth, ms);
  }
  return out;
}
