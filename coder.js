// Deterministic probability quantization + exact arithmetic coder (BigInt).
//
// Determinism rules: only IEEE-754 basic ops (+ - * /), Math.round/floor and
// integer BigInt math are used on the path from logits to the coded interval.
// Math.exp/Math.log are implementation-approximated in JS, so they are avoided.

export const FREQ_TOTAL = 1 << 24;

// ---- deterministic exp for x <= 0 -----------------------------------------
const LN2_HI = 0.6931471803691238;      // high part of ln 2
const LN2_LO = 1.9082149292705877e-10;  // low part
const INV_LN2 = 1 / 0.6931471805599453;
const POW2 = new Float64Array(80);       // POW2[j] = 2^-j, exact by halving
POW2[0] = 1;
for (let j = 1; j < POW2.length; j++) POW2[j] = POW2[j - 1] * 0.5;
const INV_FACT = [];                     // 1/n!, n = 0..13
{ let f = 1; for (let n = 0; n <= 13; n++) { if (n > 0) f *= n; INV_FACT.push(1 / f); } }

export function dexp(x) {
  if (x < -50) return 0;                 // far below one frequency unit anyway
  const k = Math.round(x * INV_LN2);     // k in [-73, 0]
  const r = (x - k * LN2_HI) - k * LN2_LO; // |r| <= ~0.35
  let p = INV_FACT[13];
  for (let n = 12; n >= 0; n--) p = p * r + INV_FACT[n];
  return p * POW2[-k];
}

// ---- logits -> integer frequency table --------------------------------------
// Every token gets freq >= 1, so every token sequence is reachable.
export function quantize(logits, freq /* Uint32Array(V) */) {
  const V = freq.length;
  let m = -Infinity;
  for (let i = 0; i < V; i++) if (logits[i] > m) m = logits[i];
  const p = quantize._buf && quantize._buf.length === V
    ? quantize._buf : (quantize._buf = new Float64Array(V));
  let S = 0;
  for (let i = 0; i < V; i++) { p[i] = dexp(logits[i] - m); S += p[i]; }
  const scale = (FREQ_TOTAL - V) / S;
  let T = 0;
  for (let i = 0; i < V; i++) { const f = 1 + Math.floor(p[i] * scale); freq[i] = f; T += f; }
  return T; // exact integer < 2^53
}

// ---- token order inside the coded interval -------------------------------------
// 'vocab': sub-intervals laid out by token id (the original layout).
// 'rank':  laid out by descending frequency, ties by ascending id, so the bottom
//          of every interval is the most likely token. Fully deterministic: the
//          sort key (TOTAL - f) * 2^16 + id is an exact integer < 2^41 and unique.
// arrange() returns the frequencies in coding order (`of`) and the token at each
// position (`ord`, null for vocab order, where position == token id).
const ID_SPACE = 65536; // > vocab size
let _keys = null, _ord = null, _of = null;
export function arrange(freq, order) {
  if (order !== 'rank') return { of: freq, ord: null };
  const V = freq.length;
  if (!_keys || _keys.length !== V) { _keys = new Float64Array(V); _ord = new Uint32Array(V); _of = new Uint32Array(V); }
  for (let i = 0; i < V; i++) _keys[i] = (FREQ_TOTAL - freq[i]) * ID_SPACE + i;
  _keys.sort(); // numeric sort of a typed array; keys are distinct, so the result is unique
  for (let k = 0; k < V; k++) { const id = _keys[k] % ID_SPACE; _ord[k] = id; _of[k] = freq[id]; }
  return { of: _of, ord: _ord };
}

// Cumulative frequency of token s in the given order, without sorting (one pass).
export function cumIn(freq, s, order) {
  if (order !== 'rank') return cumOf(freq, s);
  const fs = freq[s];
  let c = 0;
  for (let j = 0; j < freq.length; j++) {
    const f = freq[j];
    if (f > fs || (f === fs && j < s)) c += f;
  }
  return c;
}

// ---- exact arithmetic coder --------------------------------------------------
// The state is the interval [low, low+range) / 2^K. When range gets small both
// are scaled up by 2^32, so nothing is ever truncated except the floor(range/T)
// step, which encoder and decoder perform identically. The last symbol takes
// the remainder, so the sub-intervals tile the whole interval and EVERY point
// in [0,1) decodes to something.
const RENORM_BELOW = 1n << 40n;

export class Interval {
  constructor() { this.low = 0n; this.range = 1n << 64n; this.K = 64n; }
  _renorm() {
    while (this.range < RENORM_BELOW) { this.low <<= 32n; this.range <<= 32n; this.K += 32n; }
  }
  // narrow to the sub-interval of symbol with cumulative freq `cum`, freq `f`, total T
  narrow(cum, f, T) {
    this._renorm();
    const r = this.range / BigInt(T);
    const c = BigInt(cum);
    this.low += r * c;
    this.range = (cum + f === T) ? this.range - r * c : r * BigInt(f);
  }
  // which cumulative-frequency slot does the point v/2^n fall in?
  target(v, n, T) {
    this._renorm();
    const r = this.range / BigInt(T);
    const D = (v << this.K) - (this.low << n);  // (point - low) * 2^(K+n)
    let t = D / (r << n);
    if (t >= BigInt(T)) t = BigInt(T) - 1n;     // remainder belongs to last symbol
    return Number(t);
  }
  // shortest dyadic v/2^n inside [low, low+range) / 2^K
  shortest() {
    const K = this.K, high = this.low + this.range;
    for (let n = 0n; n <= K; n++) {
      const sh = K - n;
      const v = (this.low + (1n << sh) - 1n) >> sh;
      if ((v << sh) < high) return { v, n };
    }
    throw new Error('unreachable');
  }
  bitsUsed() { return Number(this.K) - bitLength(this.range) + 1; }

  // ---- interval addressing ----
  // Slot of the LAST point of the address interval [v/2^n, (v+1)/2^n).
  targetHi(v, n, T) {
    this._renorm();
    const r = this.range / BigInt(T);
    const D = ((v + 1n) << this.K) - (this.low << n);
    let t = (D - 1n) / (r << n);
    if (t >= BigInt(T)) t = BigInt(T) - 1n;
    return Number(t);
  }
  // Largest dyadic interval [v/2^n, (v+1)/2^n) inside [low, low+range) / 2^K.
  largestInside() {
    const K = this.K, high = this.low + this.range;
    for (let n = 0n; n <= K; n++) {
      const sh = K - n;
      const v = (this.low + (1n << sh) - 1n) >> sh;
      if (((v + 1n) << sh) <= high) return { v, n };
    }
    throw new Error('unreachable');
  }
  // Shortest dyadic interval inside the current interval that straddles a boundary
  // between two next-token sub-intervals: the shortest address whose page stops HERE.
  // (Call right after target()/targetHi() so the state is renormalized.)
  shortestStraddling(freq, T) {
    const K = this.K, high = this.low + this.range;
    const r = this.range / BigInt(T);
    const n0 = K - BigInt(bitLength(this.range));
    for (let n = n0 < 0n ? 0n : n0; n <= K; n++) {
      const sh = K - n, w = 1n << sh;
      let cum = 0;
      for (let i = 0; i < freq.length - 1; i++) {
        cum += freq[i];
        const b = this.low + r * BigInt(cum);        // boundary after symbol i
        const g = (b >> sh) << sh;                     // left end of the level-n cell holding b
        if (g === b || g < this.low || g + w > high) continue;
        return { v: g >> sh, n };
      }
    }
    throw new Error('no straddling interval');
  }
}

// An interval address is written as the point address of its midpoint:
// [v/2^n, (v+1)/2^n)  <->  point (2v+1)/2^(n+1). Every non-empty canonical point
// address is the midpoint of exactly one dyadic interval.
export function intervalToAddress({ v, n }) { return toAddress({ v: 2n * v + 1n, n: n + 1n }); }
export function intervalFromAddress(str) {
  const c = canonical(fromAddress(str));
  if (c.n === 0n) return { v: 0n, n: 0n };            // "" is read as the whole interval, like "g"
  return { v: (c.v - 1n) / 2n, n: c.n - 1n };
}

function bitLength(x) { return x.toString(2).length; }

export function cumOf(freq, sym) {
  let c = 0;
  for (let i = 0; i < sym; i++) c += freq[i];
  return c;
}

export function symbolAt(freq, t) {
  let c = 0;
  for (let i = 0; i < freq.length; i++) {
    if (t < c + freq[i]) return { sym: i, cum: c };
    c += freq[i];
  }
  throw new Error('target out of range');
}

// ---- addresses: bitstrings written in base32 (0-9 a-v) -------------------------
// The address is the binary fraction 0.<bits>, with implicit trailing zeros, so
// appending '0' characters never changes the page.
const ALPHA = '0123456789abcdefghijklmnopqrstuv';

export function toAddress({ v, n }) {
  let bits = n === 0n ? '' : v.toString(2).padStart(Number(n), '0');
  while (bits.length % 5) bits += '0';
  let s = '';
  for (let i = 0; i < bits.length; i += 5) s += ALPHA[parseInt(bits.slice(i, i + 5), 2)];
  return s.replace(/0+$/, '');
}

export function fromAddress(str) {
  const s = str.trim().toLowerCase().replace(/[\s\-.:/]/g, '');
  let v = 0n;
  for (const ch of s) {
    const d = ALPHA.indexOf(ch);
    if (d < 0) throw new Error(`"${ch}" is not an address character (use 0-9, a-v)`);
    v = (v << 5n) | BigInt(d);
  }
  return { v, n: BigInt(s.length * 5) };
}

// ---- ordering: shortlex over canonical bitstrings --------------------------------
// A canonical address has no trailing zero bits, so it is either empty or ends in 1.
// Ordering them by length, then numerically, gives a bijection with 0, 1, 2, ...:
//   index 0          <-> ""                 (the point 0)
//   index 2^(n-1)+j  <-> n bits, value 2j+1 (the point (2j+1)/2^n)
// So there is a first address and every address has a next one, but no last.
export function canonical({ v, n }) {
  while (n > 0n && (v & 1n) === 0n) { v >>= 1n; n -= 1n; }
  return { v, n };
}

export function toIndex(addr) {
  const { v, n } = canonical(fromAddress(addr));
  if (n === 0n) return 0n;
  return (1n << (n - 1n)) + (v - 1n) / 2n;
}

export function fromIndex(i) {
  if (i < 0n) throw new Error('no address before the first');
  if (i === 0n) return '';
  const n = BigInt(i.toString(2).length);
  const j = i - (1n << (n - 1n));
  return toAddress({ v: 2n * j + 1n, n });
}

// Interval mode: interval №i is the one whose midpoint is point №(i+1); [0,1) is №0.
export function toIndexInterval(addr) { const i = toIndex(addr); return i === 0n ? 0n : i - 1n; }
export function fromIndexInterval(i) {
  if (i < 0n) throw new Error('no address before the first');
  return fromIndex(i + 1n);
}

export function randomAddress(bits = 2048) {
  const a = new Uint8Array(bits / 8);
  crypto.getRandomValues(a);
  let v = 0n;
  for (const b of a) v = (v << 8n) | BigInt(b);
  return toAddress({ v, n: BigInt(bits) });
}
