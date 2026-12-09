// The spike's WASM engine from JS: shared by the bench page and the Deno runner. Raw exports
// (likely-wasm); Phase 3 replaces this with wasm-bindgen and a worker.

// The GGUF, `len` bytes, comes as a stream of Uint8Arrays (a fetch body, a file's `readable`),
// written straight into WASM memory and hashed there (docs/decisions/0036-load-caller-buffer.md).
// `batch`: the most tokens `prefill` may run at once.
export async function loadEngine(wasmBytes, gguf, len, maxCtx, batch = 1) {
  const { instance } = await WebAssembly.instantiate(wasmBytes, {});
  const x = instance.exports;
  batch = Math.max(1, batch | 0); // as `load` takes it
  const ptr = x.begin(len);
  if (ptr === 0) throw new Error(`no memory for ${len} bytes`);
  let at = 0;
  for await (const chunk of gguf) {
    if (at + chunk.length > len) throw new Error(`longer than ${len} bytes`);
    // A fresh view each time: memory.buffer changes when memory grows.
    new Uint8Array(x.memory.buffer, ptr + at, chunk.length).set(chunk);
    x.filled(chunk.length);
    at += chunk.length;
  }
  if (at !== len) throw new Error(`short: ${at} of ${len} bytes`);
  const r = x.load(maxCtx, batch);
  if (r !== 0) throw new Error(r === 1 ? "not a GGUF file" : "a model this engine can't run");
  const vocab = x.vocab();
  const sha256 = [...new Uint8Array(x.memory.buffer, x.sha256(), 32)]
    .map((b) => b.toString(16).padStart(2, "0")).join("");
  return {
    simd: x.simd() === 1,
    vocab,
    sha256,
    memoryBytes: () => x.memory.buffer.byteLength,
    reset: () => x.reset(),
    step: (t) => new Float32Array(x.memory.buffer, x.step(t), vocab),
    fingerprint: (steps) => (x.fingerprint(steps) >>> 0).toString(16).padStart(8, "0"),
    batch,
    // n more tokens in batches of `batch` (up to loadEngine's).
    prefill: (n, b) => {
      if (x.prefill(n, b) !== 0) throw new Error(`batch ${b}: 1 to ${batch}`);
    },
  };
}

// ms/token of the batched prefill: for each depth and each size in `batches`, fill to the depth
// (refilled each time: the cost per token grows with it), then time `steps` tokens in batches.
export async function benchPrefill(engine, depths, batches, steps, now, report) {
  for (const depth of depths) {
    for (const batch of batches) {
      engine.reset();
      engine.prefill(depth, engine.batch);
      const t0 = now();
      engine.prefill(steps, batch);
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
