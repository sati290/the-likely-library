//! The library's API (ENGINE.md, *API*): a [`Library`] holds what never changes (the forward
//! pass's weights, the tokenizer, the token cap); a [`Decoder`] turns an address into its document
//! and an [`Encoder`] a text into its address, one token per step. Each has its own KV cache,
//! frequency table and interval, so any number of them can run, interleaved, and none affects
//! another. The document rules (DESIGN.md, *Mapping*) live here, so every caller shares them.

use alloc::vec::Vec;

use crate::coder::{Address, Freqs, IntervalDecoder, IntervalEncoder};
use crate::gguf::{self, Gguf};
use crate::tokenizer::Tokenizer;
use crate::{Fnv, Forward, Model, Parallel, State};

/// The edition's token cap: a document ends at end-of-text or after this many tokens.
pub const CAP: usize = 4096;

/// End-of-text (`<|endoftext|>`): the token every document starts from, and the one that ends it.
pub const EOT: u32 = 0;

/// The forward pass, the tokenizer and the token cap, shared by every [`Decoder`] and
/// [`Encoder`] made from it. Never changed after it's made.
pub struct Library<F: Forward> {
    model: F,
    tokenizer: Tokenizer,
    cap: usize,
}

impl<'a> Library<Model<'a>> {
    /// The library for a GGUF: its forward pass ([`Model::open`]) and its tokenizer.
    pub fn open(g: &Gguf<'a>, cap: usize) -> Result<Self, gguf::Error> {
        Library::new(Model::open(g)?, Tokenizer::from_gguf(g)?, cap)
    }
}

impl<F: Forward> Library<F> {
    /// The tokenizer must be the model's (`Tokenizer::from_gguf` checks the vocabulary), and the
    /// cap at least 1 and within the context the model was trained for.
    pub fn new(model: F, tokenizer: Tokenizer, cap: usize) -> Result<Self, gguf::Error> {
        if tokenizer.n_tokens() != model.cfg().vocab {
            return Err(gguf::Error::Wrong("tokenizer.ggml.tokens"));
        }
        if cap == 0 || cap > model.cfg().ctx_train {
            return Err(gguf::Error::Wrong(
                "token cap (0, or past llama.context_length)",
            ));
        }
        Ok(Library {
            model,
            tokenizer,
            cap,
        })
    }

    pub fn tokenizer(&self) -> &Tokenizer {
        &self.tokenizer
    }

    /// A decoder with its own KV cache for the cap (allocated here, once), no document open yet.
    /// The cap stays the one it was made with.
    pub fn decoder(&self) -> Decoder<F::State> {
        Decoder {
            st: self.model.state(self.cap),
            freqs: Freqs::new(self.model.cfg().vocab),
            cap: self.cap,
            coder: None,
            next: EOT,
            tokens: 0,
            end: None,
        }
    }

    /// An encoder with its own KV cache for the cap (allocated here, once), idle.
    pub fn encoder(&self) -> Encoder<F::State> {
        Encoder {
            st: self.model.state(self.cap),
            freqs: Freqs::new(self.model.cfg().vocab),
            cap: self.cap,
            coder: IntervalEncoder::default(),
            syms: Vec::new(),
            done: 0,
            tokens: 0,
            dropped: false,
        }
    }
}

/// How a document ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The model chose end-of-text.
    Eot,
    /// The token cap was reached.
    Cap,
}

/// One decoded token: its id, its bytes (part of a UTF-8 character, possibly; none for
/// end-of-text), and its probability as the coder saw it, `freq / total` (its cost in bits is
/// `log2(total / freq)`: display only, so left to the caller).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token<'l> {
    pub id: u32,
    pub bytes: &'l [u8],
    pub freq: u32,
    pub total: u64,
}

/// Address → document, one token per [`Decoder::next`]. Made by [`Library::decoder`], and used
/// only with that library.
pub struct Decoder<S> {
    st: S,
    freqs: Freqs,
    /// The library's cap, which `st`'s KV cache is sized for.
    cap: usize,
    /// `None` until [`Decoder::open`].
    coder: Option<IntervalDecoder>,
    /// The token to run next: end-of-text first, then the last one decoded.
    next: u32,
    /// Tokens decoded, end-of-text not counted.
    tokens: usize,
    end: Option<End>,
}

impl<S: State> Decoder<S> {
    /// Opens the document at `address`, closing any other.
    pub fn open(&mut self, address: Address) {
        self.st.reset();
        self.coder = Some(IntervalDecoder::new(address));
        self.next = EOT;
        self.tokens = 0;
        self.end = None;
    }

    /// The document's next token; `None` if no document is open or it has ended. End-of-text is
    /// returned as a token (its cost is part of the address), and ends the document; so does the
    /// cap's last token.
    pub fn next<'l, F: Forward<State = S>>(
        &mut self,
        lib: &'l Library<F>,
        par: &dyn Parallel,
    ) -> Option<Token<'l>> {
        if self.end.is_some() {
            return None;
        }
        let coder = self.coder.as_mut()?;
        self.freqs
            .quantize(lib.model.step(&mut self.st, self.next, par));
        let id = coder.step(&self.freqs);
        let token = Token {
            id,
            bytes: if id == EOT {
                &[]
            } else {
                lib.tokenizer.token_bytes(id)
            },
            freq: self.freqs.freqs()[id as usize],
            total: self.freqs.total(),
        };
        if id == EOT {
            self.end = Some(End::Eot);
        } else {
            self.tokens += 1;
            self.next = id;
            if self.tokens == self.cap {
                self.end = Some(End::Cap);
            }
        }
        Some(token)
    }

    /// Tokens decoded so far, end-of-text not counted.
    pub fn tokens(&self) -> usize {
        self.tokens
    }

    /// How the document ended; `None` while it goes on.
    pub fn end(&self) -> Option<End> {
        self.end
    }

    /// Once the document has ended: its shortest address.
    pub fn shortest(&self) -> Option<Address> {
        self.end?;
        self.coder.as_ref().map(IntervalDecoder::shortest)
    }

    /// The coder fingerprint over every frequency table used so far (the self-test's).
    pub fn fingerprint(&self) -> Fnv {
        self.coder
            .as_ref()
            .map_or_else(Fnv::default, IntervalDecoder::fingerprint)
    }
}

/// A text with more tokens than the cap: no document holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong {
    pub tokens: usize,
    pub cap: usize,
}

/// What [`Encoder::step`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The shortest address of the text's standard tokenization.
    pub address: Address,
    /// Its tokens, end-of-text not counted.
    pub tokens: usize,
    /// Whether bytes no token has were left out (DESIGN.md, *Mapping*): the address is then the
    /// text's without them.
    pub dropped: bool,
}

/// Text → address, a few tokens per [`Encoder::step`]. Made by [`Library::encoder`], and used
/// only with that library.
pub struct Encoder<S> {
    st: S,
    freqs: Freqs,
    /// The library's cap, which `st`'s KV cache is sized for.
    cap: usize,
    coder: IntervalEncoder,
    /// End-of-text (the token every document starts from), the text's tokens, and end-of-text
    /// again unless they reach the cap; empty when idle. Each step runs one and codes the next.
    syms: Vec<u32>,
    /// Steps done.
    done: usize,
    /// The text's tokens, end-of-text not counted.
    tokens: usize,
    dropped: bool,
}

impl<S: State> Encoder<S> {
    /// Starts finding `text`, dropping any find under way: tokenizes it, and appends end-of-text
    /// unless it reaches the cap. Returns the steps it will take (its tokens, end-of-text
    /// included).
    pub fn start<F: Forward<State = S>>(
        &mut self,
        lib: &Library<F>,
        text: &str,
    ) -> Result<usize, TooLong> {
        self.syms.clear();
        self.done = 0;
        self.syms.push(EOT);
        self.dropped = lib.tokenizer.encode(text, &mut self.syms);
        self.tokens = self.syms.len() - 1;
        if self.tokens > self.cap {
            self.syms.clear();
            return Err(TooLong {
                tokens: self.tokens,
                cap: self.cap,
            });
        }
        if self.tokens < self.cap {
            self.syms.push(EOT);
        }
        self.st.reset();
        self.coder = IntervalEncoder::default();
        Ok(self.syms.len() - 1)
    }

    /// Codes up to `max` more tokens (at least one). Returns what was found once the last one is
    /// coded, and the encoder goes idle; `None` while there's more to do, or if it's idle.
    pub fn step<F: Forward<State = S>>(
        &mut self,
        lib: &Library<F>,
        par: &dyn Parallel,
        max: usize,
    ) -> Option<Found> {
        let steps = self.syms.len().checked_sub(1)?;
        let end = steps.min(self.done.saturating_add(max.max(1)));
        while self.done < end {
            let logits = lib.model.step(&mut self.st, self.syms[self.done], par);
            self.freqs.quantize(logits);
            self.coder.step(&self.freqs, self.syms[self.done + 1]);
            self.done += 1;
        }
        if self.done < steps {
            return None;
        }
        self.syms.clear();
        self.done = 0;
        Some(Found {
            address: self.coder.address(),
            tokens: self.tokens,
            dropped: self.dropped,
        })
    }

    /// Steps done and steps in all, for the find under way; `(0, 0)` when idle.
    pub fn progress(&self) -> (usize, usize) {
        (self.done, self.syms.len().saturating_sub(1))
    }
}
