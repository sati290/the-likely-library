//! The engine built for WASM: the wasm-bindgen API that `tools/engine.py` builds for the app. An
//! edition's engine is this `.wasm` with its glue
//! (docs/decisions/0047-engine-wasm-and-glue-per-edition.md).
//!
//! The API is `likely_engine`'s, one to one (docs/architecture.md#contracts): stream a GGUF in with
//! a [`Loader`], which opens it as a [`Model`], then make [`Decoder`]s and [`Encoder`]s from it.
//! Errors are thrown as JS `Error`s whose `name` says which (`File`, `Address`, `Unsupported`,
//! `Cap`, `TooLong`, or `Memory` for a buffer that couldn't be allocated) and whose message is the
//! engine's.

// `unsafe` only where allowed: the buffer's zeroed allocation (`zeroed`).
#![deny(unsafe_code)]

// The browser's build is SIMD128 only (docs/decisions/0044-wasm-simd128-only.md): a `RUSTFLAGS`
// in the environment replaces `.cargo/config.toml`'s, so fail rather than build scalar.
#[cfg(all(
    target_arch = "wasm32",
    target_os = "unknown",
    not(target_feature = "simd128")
))]
compile_error!(
    "the browser's build needs SIMD128: build from engine/ (.cargo/config.toml turns it on), \
     with no RUSTFLAGS set, or with -C target-feature=+simd128 in them"
);

use likely_engine as engine;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// JS's `Error`, imported rather than taken from `js-sys` and its dependencies.
    #[wasm_bindgen(js_name = Error)]
    type JsError;
    #[wasm_bindgen(constructor, js_class = "Error")]
    fn new(message: &str) -> JsError;
    #[wasm_bindgen(method, setter, js_class = "Error")]
    fn set_name(this: &JsError, name: &str);
}

/// A JS `Error` named `name`.
fn thrown(name: &str, message: &str) -> JsValue {
    let e = JsError::new(message);
    e.set_name(name);
    e.into()
}

/// The engine's error, named by its variant.
fn error(e: engine::Error) -> JsValue {
    thrown(e.name(), &e.to_string())
}

/// The edition's token cap: a document ends at end-of-text or after this many tokens.
#[wasm_bindgen(js_name = CAP)]
pub fn cap() -> usize {
    engine::CAP
}

/// The address of these bits, as base32 (a random document's, from random bytes).
#[wasm_bindgen(js_name = addressFromBytes)]
pub fn address_from_bytes(bytes: &[u8]) -> String {
    engine::Address::from_bytes(bytes).to_string()
}

/// A GGUF streamed in, chunk by chunk, into one buffer of its length, hashed on the way
/// (docs/decisions/0050-load-write-chunks.md).
#[wasm_bindgen]
pub struct Loader(engine::Loader);

#[wasm_bindgen]
impl Loader {
    /// A load of a file of `len` bytes: allocates its buffer, or throws `Memory`.
    #[wasm_bindgen(constructor)]
    pub fn new(len: usize) -> Result<Loader, JsValue> {
        let buf = zeroed(len)
            .ok_or_else(|| thrown("Memory", &format!("no memory for a file of {len} bytes")))?;
        Ok(Loader(engine::Loader::new(buf)))
    }

    /// The file's next bytes. Throws `File` if they go past its length; then nothing is written.
    pub fn write(&mut self, chunk: &[u8]) -> Result<(), JsValue> {
        self.0.write(chunk).map_err(error)
    }

    /// Bytes still to come.
    pub fn remaining(&self) -> usize {
        self.0.remaining()
    }

    /// Opens the loaded file as a model. Throws `File` if bytes are missing or it isn't a GGUF this
    /// engine reads, `Unsupported` for a model it can't run.
    pub fn finish(self) -> Result<Model, JsValue> {
        self.0.finish().map(Model).map_err(error)
    }
}

/// `len` zero bytes, or `None` if there isn't the memory. Zeroed by the allocator, which skips the
/// work on fresh pages (WASM's grown memory), where `vec![0; len]` would abort and a resize would
/// write every byte (docs/decisions/0035-no-unsafe-engine.md keeps this out of the engine).
#[allow(unsafe_code)]
fn zeroed(len: usize) -> Option<Vec<u8>> {
    if len == 0 {
        return Some(Vec::new());
    }
    let layout = std::alloc::Layout::array::<u8>(len).ok()?;
    // Safety: `layout` isn't zero-sized.
    let p = unsafe { std::alloc::alloc_zeroed(layout) };
    if p.is_null() {
        return None;
    }
    // Safety: `p` was allocated by the global allocator with this layout, and its `len` bytes are
    // initialized (zero).
    Some(unsafe { Vec::from_raw_parts(p, len, len) })
}

/// A loaded model: makes decoders and encoders, which keep its weights alive.
#[wasm_bindgen]
pub struct Model(Box<dyn engine::Model>);

#[wasm_bindgen]
impl Model {
    /// The file's SHA-256 as 64 lowercase hex digits, to check against the edition's.
    pub fn sha256(&self) -> String {
        self.0.sha256().to_string()
    }

    /// A decoder for documents of at most `cap` tokens, with its own KV cache (allocated here,
    /// once). Throws `Cap` unless 1 ≤ `cap` ≤ the model's context, `Memory` if the cache can't be
    /// allocated.
    pub fn decoder(&self, cap: usize) -> Result<Decoder, JsValue> {
        self.0.decoder(cap).map(Decoder).map_err(error)
    }

    /// An encoder for texts of at most `cap` tokens, as `decoder`.
    pub fn encoder(&self, cap: usize) -> Result<Encoder, JsValue> {
        self.0.encoder(cap).map(Encoder).map_err(error)
    }
}

/// How a document ended.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum End {
    /// The model chose end-of-text.
    Eot = "eot",
    /// The token cap was reached.
    Cap = "cap",
}

/// One decoded token.
#[wasm_bindgen(getter_with_clone)]
pub struct Token {
    /// Its bytes: part of a UTF-8 character, possibly; none for end-of-text.
    #[wasm_bindgen(readonly)]
    pub bytes: Vec<u8>,
    /// Its cost in bits, `log2(total / freq)`: for display only, never part of an address.
    #[wasm_bindgen(readonly)]
    pub bits: f64,
}

/// Address → document, one token per `next`.
#[wasm_bindgen]
pub struct Decoder(engine::Decoder);

#[wasm_bindgen]
impl Decoder {
    /// Starts the document at `address`, dropping any other. Throws `Address` for a character
    /// that is neither an address character nor a separator.
    pub fn start(&mut self, address: &str) -> Result<(), JsValue> {
        let a = engine::Address::parse(address).map_err(error)?;
        self.0.start(a);
        Ok(())
    }

    /// The document's next token; `undefined` if none was started or it has ended. End-of-text is
    /// returned as a token, and ends the document; so does the cap's last token.
    #[allow(clippy::should_implement_trait)] // JS's name for it.
    pub fn next(&mut self) -> Option<Token> {
        let t = self.0.next()?;
        Some(Token {
            bytes: self.0.bytes(t.id).to_vec(),
            bits: (t.total as f64 / f64::from(t.freq)).log2(),
        })
    }

    /// Tokens decoded so far, end-of-text not counted.
    pub fn tokens(&self) -> usize {
        self.0.tokens()
    }

    /// How the document ended; `undefined` while it goes on.
    pub fn end(&self) -> Option<End> {
        self.0.end().map(|e| match e {
            engine::End::Eot => End::Eot,
            engine::End::Cap => End::Cap,
        })
    }

    /// Once the document has ended: its shortest address.
    pub fn shortest(&self) -> Option<String> {
        self.0.shortest().map(|a| a.to_string())
    }

    /// Once the document has ended: the fewest leading bits of its address whose every
    /// continuation decodes to it (the rest can change or go); more than the address has if its
    /// implicit zeros count. Its characters: these bits over 5, rounded up.
    pub fn used(&self) -> Option<usize> {
        // At most the cap's tens of kilobits: a number, not a bigint.
        self.0.used().map(|b| b as usize)
    }

    /// The coder fingerprint over every frequency table used so far (the self-test's).
    pub fn fingerprint(&self) -> u32 {
        self.0.fingerprint().0
    }

    /// The most tokens a document holds here.
    pub fn cap(&self) -> usize {
        self.0.cap()
    }
}

/// What a find found.
#[wasm_bindgen(getter_with_clone)]
pub struct Found {
    /// The shortest address of the text's standard tokenization.
    #[wasm_bindgen(readonly)]
    pub address: String,
    /// Its tokens, end-of-text not counted.
    #[wasm_bindgen(readonly)]
    pub tokens: usize,
    /// Whether bytes no token has were left out: the address is then the text's without them.
    #[wasm_bindgen(readonly)]
    pub dropped: bool,
}

/// Text → address, a few tokens per `step`.
#[wasm_bindgen]
pub struct Encoder(engine::Encoder);

#[wasm_bindgen]
impl Encoder {
    /// Starts finding `text`, dropping any find under way. Returns the steps it will take; throws
    /// `TooLong` if it has more tokens than the cap.
    pub fn start(&mut self, text: &str) -> Result<usize, JsValue> {
        self.0.start(text).map_err(error)
    }

    /// Codes up to `max` more tokens (at least one). Returns what was found once the last one is
    /// coded; `undefined` while there's more to do, or if no find is under way.
    pub fn step(&mut self, max: usize) -> Option<Found> {
        self.0.step(max).map(|f| Found {
            address: f.address.to_string(),
            tokens: f.tokens,
            dropped: f.dropped,
        })
    }

    /// Steps done in the find under way; 0 when idle.
    pub fn done(&self) -> usize {
        self.0.progress().0
    }

    /// Steps in all in the find under way; 0 when idle.
    pub fn steps(&self) -> usize {
        self.0.progress().1
    }

    /// The most tokens a text may have here.
    pub fn cap(&self) -> usize {
        self.0.cap()
    }
}
