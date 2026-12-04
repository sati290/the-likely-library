// The model side: one token at a time, identical call sequence for encode and decode.
// Pinned to Transformers.js 3.8.1: the ONNX Runtime bundled with 4.x (1.31-dev)
// rejects this export's GroupQueryAttention when the KV cache is empty.
import { AutoTokenizer, AutoModelForCausalLM, Tensor, env }
  from 'https://cdn.jsdelivr.net/npm/@huggingface/transformers@3.8.1';
import { quantize, arrange, cumIn, Interval, symbolAt, toAddress, fromAddress, toIndex, fromIndex,
         intervalToAddress, intervalFromAddress, toIndexInterval, fromIndexInterval } from './coder.js';

// ---- the "edition": everything that defines the mapping ------------------------
export const EDITION = {
  name: 'v0-poc',
  model: 'onnx-community/SmolLM2-135M-ONNX',
  revision: 'd0ae6834f1df45e0e95b5fdae95e536f9ca7cd3f',
  dtype: 'q8',
  runtime: 'transformers.js@3.8.1 / onnxruntime-web 1.22.0-dev.20250409, wasm, 1 thread',
  pageTokens: 256,
  eos: 0,   // <|endoftext|>; also used as BOS
};

env.allowLocalModels = false;
env.backends.onnx.wasm.numThreads = 1;  // keep reductions in a fixed order

let tokenizer, model;

export async function load(onProgress) {
  const opts = { revision: EDITION.revision, progress_callback: onProgress };
  tokenizer = await AutoTokenizer.from_pretrained(EDITION.model, opts);
  model = await AutoModelForCausalLM.from_pretrained(EDITION.model,
    { ...opts, dtype: EDITION.dtype, device: 'wasm' });
}

// A stepper feeds one token per call and returns the next-token logits.
function stepper() {
  let past = null, pos = 0;
  return async (tok) => {
    pos++;
    const inputs = {
      input_ids: new Tensor('int64', BigInt64Array.of(BigInt(tok)), [1, 1]),
      attention_mask: new Tensor('int64', new BigInt64Array(pos).fill(1n), [1, pos]),
    };
    if (past) inputs.past_key_values = past;
    const out = await model(inputs);
    past = model.getPastKeyValues(out, past); // present.* -> past_key_values.*
    return out.logits.data; // Float32Array(V) for the single position
  };
}

const V = 49152;
const freq = new Uint32Array(V);

function log2(x) { return Math.log2(x); } // display only, never on the coding path

// Two ways to read an address (see DESIGN.md):
//  point:    the address is the point 0.<bits>000... ; decode until EOS or the page limit.
//  interval: the address is the dyadic interval [v/2^n, (v+1)/2^n) whose midpoint is that
//            point; the page is only the tokens the WHOLE interval agrees on, so its cost
//            can never exceed the address length.
export const MODES = ['point', 'interval'];
export const ORDERS = ['vocab', 'rank'];

export function indexOf(address, mode) { return mode === 'interval' ? toIndexInterval(address) : toIndex(address); }
export function addressAt(i, mode) { return mode === 'interval' ? fromIndexInterval(i) : fromIndex(i); }
function addrOf(span, mode) { return mode === 'interval' ? intervalToAddress(span) : toAddress(span); }

// Decode an address into a page. onToken(text, tokens) streams progress.
// end: 'eos' (model ended the text), 'limit' (page full), 'open' (interval mode:
// the address doesn't decide the next token).
export async function decode(address, { mode = 'point', order = 'vocab', onToken, signal, fingerprint } = {}) {
  const { v, n } = mode === 'interval' ? intervalFromAddress(address) : fromAddress(address);
  const step = stepper();
  const iv = new Interval();
  const tokens = [];
  let bits = 0, fp = 0x811c9dc5, end = 'limit', span = null;
  let logits = await step(EDITION.eos);
  for (let i = 0; i < EDITION.pageTokens; i++) {
    if (signal?.aborted) throw new DOMException('aborted', 'AbortError');
    const T = quantize(logits, freq);
    if (fingerprint) fp = fnv(fp, freq);
    const { of, ord } = arrange(freq, order);          // frequencies in coding order
    const { sym: k, cum } = symbolAt(of, iv.target(v, n, T));
    if (mode === 'interval' && iv.targetHi(v, n, T) >= cum + of[k]) {
      end = 'open';
      span = iv.shortestStraddling(of, T);
      break;
    }
    const sym = ord ? ord[k] : k;
    iv.narrow(cum, of[k], T);
    bits -= log2(of[k] / T);
    if (sym === EDITION.eos) { end = 'eos'; break; }
    tokens.push(sym);
    onToken?.(detok(tokens), tokens);
    if (i + 1 < EDITION.pageTokens) logits = await step(sym);
  }
  if (!span) span = mode === 'interval' ? iv.largestInside() : iv.shortest();
  return { text: detok(tokens), tokens, bits, end, shortest: addrOf(span, mode),
           fingerprint: (fp >>> 0).toString(16).padStart(8, '0') };
}

// Encode a complete text (followed by EOS unless it fills the page) into its shortest address.
export async function encode(text, { mode = 'point', order = 'vocab', onProgress, signal } = {}) {
  const tokens = tokenizer.encode(text, { add_special_tokens: false });
  if (detok(tokens) !== text) throw new Error('tokenizer does not round-trip this text exactly');
  if (tokens.length > EDITION.pageTokens) throw new Error(`text is ${tokens.length} tokens; a page holds ${EDITION.pageTokens}`);
  const syms = tokens.length < EDITION.pageTokens ? [...tokens, EDITION.eos] : tokens;
  const step = stepper();
  const iv = new Interval();
  let bits = 0;
  let logits = await step(EDITION.eos);
  for (let i = 0; i < syms.length; i++) {
    if (signal?.aborted) throw new DOMException('aborted', 'AbortError');
    const T = quantize(logits, freq);
    const s = syms[i];
    iv.narrow(cumIn(freq, s, order), freq[s], T);
    bits -= log2(freq[s] / T);
    onProgress?.(i + 1, syms.length);
    if (i + 1 < syms.length) logits = await step(s);
  }
  const span = mode === 'interval' ? iv.largestInside() : iv.shortest();
  return { address: addrOf(span, mode), tokens: tokens.length, bits };
}

// Move to the neighbouring page in the ordering. A page's position is its shortest
// address, so an address that is a longer duplicate of an earlier page is skipped.
// dir = +1 (next) or -1 (prev). Returns null when there is nothing before `from`.
export async function neighbour(from, dir, { mode = 'point', order = 'vocab', onSkip, onToken, signal } = {}) {
  let i = indexOf(from, mode);
  let skipped = 0;
  for (;;) {
    i += BigInt(dir);
    if (i < 0n) return null;
    const address = addressAt(i, mode);
    const res = await decode(address, { mode, order, onToken, signal });
    if (res.shortest === address) return { address, index: i, skipped, ...res };
    skipped++;
    onSkip?.(skipped, address, res.shortest);
  }
}


function detok(tokens) {
  if (tokens.length === 0) return '';
  return tokenizer.decode(tokens, { skip_special_tokens: false, clean_up_tokenization_spaces: false });
}

function fnv(h, arr) {
  for (let i = 0; i < arr.length; i++) { h ^= arr[i]; h = Math.imul(h, 0x01000193); }
  return h;
}
