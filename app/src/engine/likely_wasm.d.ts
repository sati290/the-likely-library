/* tslint:disable */
/* eslint-disable */
/**
 * How a document ended.
 */

export type End = "eot" | "cap";

/**
 * The edition's token cap: a document ends at end-of-text or after this many tokens.
 */
export function CAP(): number;

/**
 * Address → document, one token per `next`.
 */
export class Decoder {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * The most tokens a document holds here.
     */
    cap(): number;
    /**
     * How the document ended; `undefined` while it goes on.
     */
    end(): End | undefined;
    /**
     * The coder fingerprint over every frequency table used so far (the self-test's).
     */
    fingerprint(): number;
    /**
     * The document's next token; `undefined` if none was started or it has ended. End-of-text is
     * returned as a token, and ends the document; so does the cap's last token.
     */
    next(): Token | undefined;
    /**
     * Once the document has ended: its shortest address.
     */
    shortest(): string | undefined;
    /**
     * Starts the document at `address`, dropping any other. Throws `Address` for a character
     * that is neither an address character nor a separator.
     */
    start(address: string): void;
    /**
     * Tokens decoded so far, end-of-text not counted.
     */
    tokens(): number;
    /**
     * Once the document has ended: the fewest leading bits of its address whose every
     * continuation decodes to it (the rest can change or go); more than the address has if its
     * implicit zeros count. Its characters: these bits over 5, rounded up.
     */
    used(): number | undefined;
}

/**
 * Text → address, a few tokens per `step`.
 */
export class Encoder {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * The most tokens a text may have here.
     */
    cap(): number;
    /**
     * Steps done in the find under way; 0 when idle.
     */
    done(): number;
    /**
     * Starts finding `text`, dropping any find under way. Returns the steps it will take; throws
     * `TooLong` if it has more tokens than the cap.
     */
    start(text: string): number;
    /**
     * Codes up to `max` more tokens (at least one). Returns what was found once the last one is
     * coded; `undefined` while there's more to do, or if no find is under way.
     */
    step(max: number): Found | undefined;
    /**
     * Steps in all in the find under way; 0 when idle.
     */
    steps(): number;
}

/**
 * What a find found.
 */
export class Found {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * The shortest address of the text's standard tokenization.
     */
    readonly address: string;
    /**
     * Whether bytes no token has were left out: the address is then the text's without them.
     */
    readonly dropped: boolean;
    /**
     * Its tokens, end-of-text not counted.
     */
    readonly tokens: number;
}

/**
 * A GGUF streamed in, chunk by chunk, into one buffer of its length, hashed on the way
 * (docs/decisions/0050-load-write-chunks.md).
 */
export class Loader {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Opens the loaded file as a model. Throws `File` if bytes are missing or it isn't a GGUF this
     * engine reads, `Unsupported` for a model it can't run.
     */
    finish(): Model;
    /**
     * A load of a file of `len` bytes: allocates its buffer, or throws `Memory`.
     */
    constructor(len: number);
    /**
     * Bytes still to come.
     */
    remaining(): number;
    /**
     * The file's next bytes. Throws `File` if they go past its length; then nothing is written.
     */
    write(chunk: Uint8Array | number[]): void;
}

/**
 * A loaded model: makes decoders and encoders, which keep its weights alive.
 */
export class Model {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * A decoder for documents of at most `cap` tokens, with its own KV cache (allocated here,
     * once). Throws `Cap` unless 1 ≤ `cap` ≤ the model's context, `Memory` if the cache can't be
     * allocated.
     */
    decoder(cap: number): Decoder;
    /**
     * An encoder for texts of at most `cap` tokens, as `decoder`.
     */
    encoder(cap: number): Encoder;
    /**
     * The file's SHA-256 as 64 lowercase hex digits, to check against the edition's.
     */
    sha256(): string;
}

/**
 * One decoded token.
 */
export class Token {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Its cost in bits, `log2(total / freq)`: for display only, never part of an address.
     */
    readonly bits: number;
    /**
     * Its bytes: part of a UTF-8 character, possibly; none for end-of-text.
     */
    readonly bytes: Uint8Array;
}

/**
 * The address of these bits, as base32 (a random document's, from random bytes).
 */
export function addressFromBytes(bytes: Uint8Array | number[]): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly CAP: () => number;
    readonly __wbg_decoder_free: (a: number, b: number) => void;
    readonly __wbg_encoder_free: (a: number, b: number) => void;
    readonly __wbg_found_free: (a: number, b: number) => void;
    readonly __wbg_get_found_address: (a: number) => [number, number];
    readonly __wbg_get_found_dropped: (a: number) => number;
    readonly __wbg_get_found_tokens: (a: number) => number;
    readonly __wbg_get_token_bits: (a: number) => number;
    readonly __wbg_get_token_bytes: (a: number) => [number, number];
    readonly __wbg_loader_free: (a: number, b: number) => void;
    readonly __wbg_model_free: (a: number, b: number) => void;
    readonly __wbg_token_free: (a: number, b: number) => void;
    readonly addressFromBytes: (a: number, b: number) => [number, number];
    readonly decoder_cap: (a: number) => number;
    readonly decoder_end: (a: number) => number;
    readonly decoder_fingerprint: (a: number) => number;
    readonly decoder_next: (a: number) => number;
    readonly decoder_shortest: (a: number) => [number, number];
    readonly decoder_start: (a: number, b: number, c: number) => [number, number];
    readonly decoder_tokens: (a: number) => number;
    readonly decoder_used: (a: number) => number;
    readonly encoder_cap: (a: number) => number;
    readonly encoder_done: (a: number) => number;
    readonly encoder_start: (a: number, b: number, c: number) => [number, number, number];
    readonly encoder_step: (a: number, b: number) => number;
    readonly encoder_steps: (a: number) => number;
    readonly loader_finish: (a: number) => [number, number, number];
    readonly loader_new: (a: number) => [number, number, number];
    readonly loader_remaining: (a: number) => number;
    readonly loader_write: (a: number, b: number, c: number) => [number, number];
    readonly model_decoder: (a: number, b: number) => [number, number, number];
    readonly model_encoder: (a: number, b: number) => [number, number, number];
    readonly model_sha256: (a: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
