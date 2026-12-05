// The model side: one token at a time, identical call sequence for encode and decode.
// Pinned to Transformers.js 3.8.1: the ONNX Runtime bundled with 4.x (1.31-dev)
// rejects this export's GroupQueryAttention when the KV cache is empty.
import {
  AutoTokenizer,
  AutoModelForCausalLM,
  Tensor,
  env,
} from 'https://cdn.jsdelivr.net/npm/@huggingface/transformers@3.8.1';
import { quantize, Interval, cumOf, symbolAt, toAddress, fromAddress } from './coder.js';

// ---- the "edition": everything that defines the mapping ------------------------
export const EDITION = {
  name: 'v1-poc',
  model: 'onnx-community/SmolLM2-135M-ONNX',
  revision: 'd0ae6834f1df45e0e95b5fdae95e536f9ca7cd3f',
  dtype: 'q8',
  runtime: 'transformers.js@3.8.1 / onnxruntime-web 1.22.0-dev.20250409, wasm, 1 thread',
  maxTokens: 4096, // a document ends at EOS or here (bounds KV memory: ~46 KB per token)
  eos: 0, // <|endoftext|>; also used as BOS
};

// Presentation only, not part of the mapping: documents are shown in pages of this many tokens.
export const PAGE_TOKENS = 256;

env.allowLocalModels = false;
env.backends.onnx.wasm.numThreads = 1; // keep reductions in a fixed order

let tokenizer, model;

export async function load(onProgress) {
  const opts = { revision: EDITION.revision, progress_callback: onProgress };
  tokenizer = await AutoTokenizer.from_pretrained(EDITION.model, opts);
  model = await AutoModelForCausalLM.from_pretrained(EDITION.model, {
    ...opts,
    dtype: EDITION.dtype,
    device: 'wasm',
  });
}

// A stepper feeds one token per call and returns the next-token logits.
function stepper() {
  let past = null,
    pos = 0;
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

function log2(x) {
  return Math.log2(x);
} // display only, never on the coding path

// The WASM model call resolves without ever giving the browser's event loop a turn,
// so a decode loop would freeze the page (no repaint, no Stop). Yield once per token
// via a MessageChannel task (no 4 ms clamp, unlike setTimeout).
const channel = new MessageChannel();
const waiting = [];
channel.port1.onmessage = () => waiting.shift()?.();
function yieldToEventLoop() {
  return new Promise((r) => {
    waiting.push(r);
    channel.port2.postMessage(0);
  });
}

// An address names a whole document: the point 0.<bits>000... decoded until EOS
// (or EDITION.maxTokens). A Document keeps the decoder state (model KV cache +
// coder interval), so pages are generated on demand and earlier ones stay cached.
export class Document {
  constructor(address) {
    this.address = address;
    ({ v: this.v, n: this.n } = fromAddress(address));
    this.step = stepper();
    this.iv = new Interval();
    this.logits = null; // next-token logits, pending (invariant between calls)
    this.tokens = [];
    this.bits = 0;
    this.end = null; // null while open, then 'eos' or 'cap'
    this.pageEnds = []; // token index where each finished page ends
    this.charEnds = []; // character offset where each finished page ends
    this.text = ''; // text of all finished pages
    this.shortest = null; // shortest address, known once the document has ended
    this.fp = 0x811c9dc5;
  }
  get pages() {
    return this.pageEnds.length;
  }
  get ended() {
    return this.end !== null;
  }

  page(k) {
    // 1-based
    return this.text.slice(k > 1 ? this.charEnds[k - 2] : 0, this.charEnds[k - 1]);
  }

  // Decode until the current page is full or the document ends. Safe to abort:
  // the state is only ever left between tokens, and the next call carries on.
  async fillPage({ onToken, signal, fingerprint } = {}) {
    if (this.ended) return false;
    if (this.logits === null) this.logits = await this.step(EDITION.eos);
    const start = this.pages ? this.pageEnds[this.pages - 1] : 0;
    while (this.tokens.length < start + PAGE_TOKENS) {
      await yieldToEventLoop();
      if (signal?.aborted) throw new DOMException('aborted', 'AbortError');
      const T = quantize(this.logits, freq);
      if (fingerprint) this.fp = fnv(this.fp, freq);
      const { sym, cum } = symbolAt(freq, this.iv.target(this.v, this.n, T));
      this.iv.narrow(cum, freq[sym], T);
      this.bits -= log2(freq[sym] / T);
      if (sym === EDITION.eos) {
        this.end = 'eos';
        break;
      }
      this.tokens.push(sym);
      onToken?.(detok(this.tokens.slice(start)), this.tokens.length - start);
      if (this.tokens.length >= EDITION.maxTokens) {
        this.end = 'cap';
        break;
      }
      this.logits = await this.step(sym);
    }
    if (this.ended) this.shortest = toAddress(this.iv.shortest());
    const end = this.tokens.length;
    if (end === start && this.pages > 0) return false; // ended exactly on a page boundary
    // Page boundaries are cut on characters of the full decoded text, so a character
    // split across tokens (emoji, CJK) is never broken between two pages.
    let txt = detok(this.tokens);
    if (!this.ended) txt = txt.replace(/�+$/, '');
    this.text = txt;
    this.pageEnds.push(end);
    this.charEnds.push(txt.length);
    return true;
  }

  get fingerprint() {
    return (this.fp >>> 0).toString(16).padStart(8, '0');
  }
}

// Decode a whole document at once (self-test and tooling).
export async function decode(address, { signal, fingerprint } = {}) {
  const doc = new Document(address);
  while (!doc.ended) await doc.fillPage({ signal, fingerprint });
  return {
    text: doc.text,
    tokens: doc.tokens,
    bits: doc.bits,
    end: doc.end,
    shortest: doc.shortest,
    fingerprint: doc.fingerprint,
    pages: doc.pages,
  };
}

// Encode a complete document (followed by EOS unless it reaches the cap) into its shortest address.
export async function encode(text, { onProgress, signal } = {}) {
  const tokens = tokenizer.encode(text, { add_special_tokens: false });
  if (detok(tokens) !== text) throw new Error('tokenizer does not round-trip this text exactly');
  if (tokens.length > EDITION.maxTokens)
    throw new Error(
      `text is ${tokens.length} tokens; a document holds at most ${EDITION.maxTokens}`,
    );
  const syms = tokens.length < EDITION.maxTokens ? [...tokens, EDITION.eos] : tokens;
  const step = stepper();
  const iv = new Interval();
  let bits = 0;
  let logits = await step(EDITION.eos);
  for (let i = 0; i < syms.length; i++) {
    await yieldToEventLoop();
    if (signal?.aborted) throw new DOMException('aborted', 'AbortError');
    const T = quantize(logits, freq);
    const s = syms[i];
    iv.narrow(cumOf(freq, s), freq[s], T);
    bits -= log2(freq[s] / T);
    onProgress?.(i + 1, syms.length);
    if (i + 1 < syms.length) logits = await step(s);
  }
  return { address: toAddress(iv.shortest()), tokens: tokens.length, bits };
}

function detok(tokens) {
  if (tokens.length === 0) return '';
  return tokenizer.decode(tokens, {
    skip_special_tokens: false,
    clean_up_tokenization_spaces: false,
  });
}

function fnv(h, arr) {
  for (let i = 0; i < arr.length; i++) {
    h ^= arr[i];
    h = Math.imul(h, 0x01000193);
  }
  return h;
}
