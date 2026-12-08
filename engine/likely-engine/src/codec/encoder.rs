//! [`Encoder`]: text → address.

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::{EOT, Found};
use crate::coder::{Freqs, IntervalEncoder};
use crate::error::Error;
use crate::model::State;
use crate::par::Parallel;

/// Text → address, a few tokens per [`Encoder::step`]. Made by `Model::encoder`.
pub struct Encoder<'a> {
    /// Its model's tokenizer too (`SealedState::tokenizer`), checked present in [`Encoder::new`].
    st: Box<dyn State + 'a>,
    freqs: Freqs,
    /// The cap `st`'s KV cache is sized for.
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

impl<'a> Encoder<'a> {
    /// Tokens per forward pass (docs/spec/engine.md#memory): scratch for this many tokens is
    /// allocated with the encoder.
    pub const BATCH: usize = 16;

    /// Idle. `st` has a KV cache for `cap`; `None` if its model has no tokenizer.
    pub(crate) fn new(st: Box<dyn State + 'a>, cap: usize) -> Option<Self> {
        let vocab = st.tokenizer()?.n_tokens();
        Some(Encoder {
            st,
            freqs: Freqs::new(vocab),
            cap,
            coder: IntervalEncoder::default(),
            syms: Vec::new(),
            done: 0,
            tokens: 0,
            dropped: false,
        })
    }

    /// Starts finding `text`, dropping any find under way: tokenizes it, and appends end-of-text
    /// unless it reaches the cap. Returns the steps it will take (its tokens, end-of-text
    /// included); [`Error::TooLong`] if it has more tokens than the cap.
    pub fn start(&mut self, text: &str) -> Result<usize, Error> {
        self.syms.clear();
        self.done = 0;
        self.syms.push(EOT);
        let tokenizer = self.st.tokenizer().expect("checked in Encoder::new");
        self.dropped = tokenizer.encode(text, &mut self.syms);
        self.tokens = self.syms.len() - 1;
        if self.tokens > self.cap {
            self.syms.clear();
            return Err(Error::TooLong {
                tokens: self.tokens,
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
    pub fn step(&mut self, par: &dyn Parallel, max: usize) -> Option<Found> {
        let steps = self.syms.len().checked_sub(1)?;
        let end = steps.min(self.done.saturating_add(max.max(1)));
        let vocab = self.freqs.freqs().len();
        while self.done < end {
            let n = (end - self.done).min(self.st.batch());
            let logits = self
                .st
                .step_batch(&self.syms[self.done..self.done + n], par);
            for (i, l) in logits.chunks_exact(vocab).enumerate() {
                self.freqs.quantize(l);
                self.coder.step(&self.freqs, self.syms[self.done + i + 1]);
            }
            self.done += n;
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

    /// The most tokens a text may have here.
    pub fn cap(&self) -> usize {
        self.cap
    }
}
