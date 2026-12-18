//! [`Decoder`]: address → document.

use alloc::boxed::Box;

use super::{EOT, End, Token};
use crate::coder::{Address, Freqs, IntervalDecoder};
use crate::model::State;
use crate::{Error, Fnv};

/// Address → document, one token per `next` (it is an [`Iterator`]). Made by `Model::decoder`.
pub struct Decoder {
    /// Its model's tokenizer too (`SealedState::tokenizer`).
    st: Box<dyn State>,
    freqs: Freqs,
    /// The cap `st`'s KV cache is sized for.
    cap: usize,
    /// `None` until [`Decoder::start`].
    coder: Option<IntervalDecoder>,
    /// The token to run next: end-of-text first, then the last one decoded.
    input: u32,
    /// Tokens decoded, end-of-text not counted.
    tokens: usize,
    end: Option<End>,
}

impl Decoder {
    /// No document yet. `st` has a KV cache for `cap`. [`Error::Memory`] if its frequency table
    /// can't be allocated.
    pub(crate) fn new(st: Box<dyn State>, cap: usize) -> Result<Self, Error> {
        let vocab = st.tokenizer().n_tokens();
        Ok(Decoder {
            st,
            freqs: Freqs::try_new(vocab)?,
            cap,
            coder: None,
            input: EOT,
            tokens: 0,
            end: None,
        })
    }

    /// Starts the document at `address`, dropping any other.
    pub fn start(&mut self, address: Address) {
        self.st.reset();
        self.coder = Some(IntervalDecoder::new(address));
        self.input = EOT;
        self.tokens = 0;
        self.end = None;
    }

    /// A token's bytes (part of a UTF-8 character, possibly); none for end-of-text. `id` is one
    /// `next` returned.
    pub fn bytes(&self, id: u32) -> &[u8] {
        if id == EOT {
            &[]
        } else {
            self.st.tokenizer().token_bytes(id)
        }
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

    /// Once the document has ended: the fewest leading bits of its address whose every
    /// continuation decodes to it (the rest can change or go); more than the address has if its
    /// implicit zeros count. Its characters are these bits rounded up to whole characters.
    pub fn used(&self) -> Option<u64> {
        self.end?;
        self.coder.as_ref().map(IntervalDecoder::used)
    }

    /// The coder fingerprint over every frequency table used so far (the self-test's).
    pub fn fingerprint(&self) -> Fnv {
        self.coder
            .as_ref()
            .map_or_else(Fnv::default, IntervalDecoder::fingerprint)
    }

    /// The most tokens a document holds here.
    pub fn cap(&self) -> usize {
        self.cap
    }
}

impl Iterator for Decoder {
    type Item = Token;

    /// The document's next token; `None` if no document was started or it has ended. End-of-text
    /// is returned as a token (its cost is part of the address), and ends the document; so does
    /// the cap's last token. A started document can be decoded again with [`Decoder::start`].
    fn next(&mut self) -> Option<Token> {
        if self.end.is_some() {
            return None;
        }
        let coder = self.coder.as_mut()?;
        self.freqs.quantize(self.st.step(self.input));
        let id = coder.step(&self.freqs);
        if id == EOT {
            self.end = Some(End::Eot);
        } else {
            self.tokens += 1;
            self.input = id;
            if self.tokens == self.cap {
                self.end = Some(End::Cap);
            }
        }
        Some(Token {
            id,
            freq: self.freqs.freqs()[id as usize],
            total: self.freqs.total(),
        })
    }
}
