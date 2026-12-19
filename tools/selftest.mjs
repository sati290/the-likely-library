// The self-test's golden values for an edition, from its golden engine build, as the app's
// self-test gets them: find the sample, then decode the address found to its end
// (docs/decisions/0066-self-test-golden-values-in-the-record.md). `tools/edition.py cut` runs it
// and pins what it prints in the record's [selftest].
//
//     node tools/selftest.mjs GLUE.js ENGINE.wasm EDITION.gguf SELFTEST.json
//
// SELFTEST.json is app/src/selftest.json, the sample's one home. Prints one JSON line,
// {"address": …, "fingerprint": "<8 hex digits>"}, if the sample comes back whole with the address
// as its shortest; otherwise exits 1 with why. Node 22 or later, no packages.
import { openSync, readFileSync, readSync, closeSync, fstatSync } from "node:fs";
import { pathToFileURL } from "node:url";

const [glue, wasm, gguf, selftest] = process.argv.slice(2);
if (!selftest) {
  console.error("usage: node tools/selftest.mjs GLUE.js ENGINE.wasm EDITION.gguf SELFTEST.json");
  process.exit(2);
}
const { sample } = JSON.parse(readFileSync(selftest, "utf-8"));

const engine = await import(pathToFileURL(glue).href);
engine.initSync({ module: new WebAssembly.Module(readFileSync(wasm)) });

// Streamed in chunks, as the app loads it: the engine keeps one buffer of the file's length.
const fd = openSync(gguf, "r");
const loader = new engine.Loader(fstatSync(fd).size);
const chunk = new Uint8Array(1 << 24);
for (let n; (n = readSync(fd, chunk)) > 0; ) loader.write(chunk.subarray(0, n));
closeSync(fd);
const model = loader.finish();
const cap = engine.CAP();

const encoder = model.encoder(cap);
encoder.start(sample);
let found;
while (!(found = encoder.step(1 << 20)));
const { address, dropped } = found;

const decoder = model.decoder(cap);
decoder.start(address);
const bytes = [];
for (let token; (token = decoder.next()); token.free()) bytes.push(...token.bytes);
const text = new TextDecoder().decode(Uint8Array.from(bytes));
const shortest = decoder.shortest();

/** Why the sample didn't come back whole, with the address as its shortest, if it didn't. */
function problem() {
  if (dropped) return "find dropped bytes of it";
  if (text !== sample) return `it came back as ${JSON.stringify(text)}`;
  if (shortest !== address) return `its shortest address came back as ${shortest}, not ${address}`;
}
const why = problem();
if (why) {
  console.error(`the self-test's sample: ${why}`);
  process.exit(1);
}
console.log(JSON.stringify({ address, fingerprint: decoder.fingerprint().toString(16).padStart(8, "0") }));
