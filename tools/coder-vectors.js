// Test vectors for the engine's coder (docs/ENGINE.md, *Coder*), made by the POC's coder
// (`poc/coder.js`), which serves as an independent oracle. No model: the frequency tables come
// from synthetic logits that `engine/likely-engine/tests/coder.rs` makes the same way.
//
//   deno run --allow-read --allow-write tools/coder-vectors.js
//
// writes `engine/likely-engine/tests/coder-vectors.json`.

import {
  quantize, Interval, cumOf, symbolAt, toAddress, fromAddress,
} from '../poc/coder.js';

// ---- the synthetic model ------------------------------------------------------------------------
// xorshift32; logits from its top 24 bits, in [−spread/2, spread/2), plus `bias0` on token 0
// (end-of-text), computed in f64 and rounded to f32. The state mixes in each token stepped.

function xs32(s) {
  s = (s ^ (s << 13)) >>> 0;
  s = (s ^ (s >>> 17)) >>> 0;
  return (s ^ (s << 5)) >>> 0;
}

function mix(state, tok) {
  return Math.imul(state ^ (tok + 1), 0x9e3779b1) >>> 0 || 1;
}

function logits(state, { v, spread, bias0 }) {
  const l = new Float32Array(v);
  let s = state;
  for (let i = 0; i < v; i++) {
    s = xs32(s);
    l[i] = (s >>> 8) / 16777216 * spread - spread / 2 + (i === 0 ? bias0 : 0);
  }
  return l;
}

function fnv(h, arr) {
  for (let i = 0; i < arr.length; i++) h = Math.imul(h ^ arr[i], 0x01000193);
  return h >>> 0;
}

const hex = (h) => h.toString(16).padStart(8, '0');

// ---- vectors ---------------------------------------------------------------------------------

// One table: its total, fingerprint and a few frequencies.
function quantizeCase(c) {
  const freq = new Uint32Array(c.v);
  const total = quantize(logits(c.seed, c), freq);
  const at = [0, 1, c.v >> 1, c.v - 1].filter((i, k, a) => i < c.v && a.indexOf(i) === k);
  return { ...c, total, fp: hex(fnv(0x811c9dc5, freq)), at, freq: at.map((i) => freq[i]) };
}

// Decode an address as `poc/library.js` does: start with token 0, stop at end-of-text or the cap.
function decodeCase(c) {
  const { v, n } = fromAddress(c.address);
  const iv = new Interval();
  const freq = new Uint32Array(c.v);
  let state = mix(c.seed, 0);
  let fp = 0x811c9dc5;
  const symbols = [];
  let end = 'cap';
  while (symbols.length < c.cap) {
    const T = quantize(logits(state, c), freq);
    fp = fnv(fp, freq);
    const { sym, cum } = symbolAt(freq, iv.target(v, n, T));
    iv.narrow(cum, freq[sym], T);
    if (sym === 0) { end = 'eos'; break; }
    symbols.push(sym);
    state = mix(state, sym);
  }
  return { ...c, symbols, end, shortest: toAddress(iv.shortest()), fp: hex(fp) };
}

// Encode symbols, followed by end-of-text unless they reach the cap.
function encodeCase(c) {
  const syms = c.symbols.length < c.cap ? [...c.symbols, 0] : c.symbols;
  const iv = new Interval();
  const freq = new Uint32Array(c.v);
  let state = mix(c.seed, 0);
  for (const s of syms) {
    const T = quantize(logits(state, c), freq);
    iv.narrow(cumOf(freq, s), freq[s], T);
    state = mix(state, s);
  }
  return { ...c, address: toAddress(iv.shortest()) };
}

let rng = 0x2545f491;
function random(n) {
  const out = [];
  for (let i = 0; i < n; i++) out.push(rng = xs32(rng));
  return out;
}
function randomAddress(bits) {
  let v = 0n;
  for (const w of random(bits / 32)) v = (v << 32n) | BigInt(w);
  return toAddress({ v, n: BigInt(bits) });
}

const quantizeCases = [
  { v: 1, seed: 1, spread: 10, bias0: 0 },
  { v: 2, seed: 2, spread: 10, bias0: 0 },
  { v: 7, seed: 3, spread: 0, bias0: 0 },        // all equal
  { v: 7, seed: 4, spread: 0, bias0: 60 },       // the rest below dexp's −50 cut-off
  { v: 300, seed: 5, spread: 120, bias0: 0 },    // many below the cut-off
  { v: 300, seed: 6, spread: 1, bias0: 0 },
  { v: 49152, seed: 7, spread: 24, bias0: 0 },   // SmolLM2's vocabulary
  { v: 49152, seed: 8, spread: 40, bias0: 30 },
].map(quantizeCase);

const small = { v: 300, spread: 16, bias0: 0 };
const peaked = { v: 300, spread: 40, bias0: 0 };   // ~9 bits a token, a random page's worst
const big = { v: 49152, spread: 24, bias0: 0 };
const addresses = [
  '', '0', '1', 'v', 'vvvv', '00001', 'h', '8000', 'abcdefghijklmnopqrstuv0123456789',
  randomAddress(128), randomAddress(2048),
];

const decodeCases = [];
for (const [i, a] of addresses.entries()) {
  decodeCases.push(decodeCase({ ...small, seed: 100 + i, cap: 64, address: a }));
}
decodeCases.push(decodeCase({ ...peaked, seed: 200, cap: 400, address: randomAddress(2048) }));
decodeCases.push(decodeCase({ ...peaked, seed: 201, cap: 400, address: '' }));
decodeCases.push(decodeCase({ ...small, bias0: 4, seed: 202, cap: 400, address: randomAddress(2048) }));
decodeCases.push(decodeCase({ ...big, seed: 300, cap: 48, address: randomAddress(2048) }));
decodeCases.push(decodeCase({ ...big, seed: 301, cap: 8, address: 'q' }));

const encodeCases = [
  { ...small, seed: 400, cap: 64, symbols: [] },
  { ...small, seed: 401, cap: 64, symbols: [5] },
  { ...small, seed: 402, cap: 3, symbols: [1, 2, 3] },                // reaches the cap: no end-of-text
  { ...small, seed: 403, cap: 64, symbols: [299, 299, 299, 1, 1, 1] }, // the top of each interval
  { ...small, seed: 404, cap: 200, symbols: random(150).map((w) => 1 + w % 299) },
  { ...peaked, seed: 405, cap: 400, symbols: random(300).map((w) => 1 + w % 299) },
  { ...big, seed: 406, cap: 64, symbols: random(40).map((w) => 1 + w % 49151) },
].map(encodeCase);

// Address parsing: what `fromAddress` reads (bits) and what `toAddress` writes back.
const addressCases = [
  '', '0', '000', 'V', ' a-b.c:d/e ', '10', 'g0g0', 'vvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvv',
].map((input) => {
  const { v, n } = fromAddress(input);
  return { input, n: Number(n), v: v.toString(16), canonical: toAddress({ v, n }) };
});

// One case per line, so diffs stay readable.
const sections = { quantize: quantizeCases, decode: decodeCases, encode: encodeCases, address: addressCases };
const json = '{\n "note": "Made by tools/coder-vectors.js from poc/coder.js; the synthetic model is described there.",\n'
  + Object.entries(sections)
    .map(([k, cases]) => ` "${k}": [\n${cases.map((c) => '  ' + JSON.stringify(c)).join(',\n')}\n ]`)
    .join(',\n')
  + '\n}\n';
const path = new URL('../engine/likely-engine/tests/coder-vectors.json', import.meta.url);
await Deno.writeTextFile(path, json);
console.log(`wrote ${decodeURIComponent(path.pathname)}`);
