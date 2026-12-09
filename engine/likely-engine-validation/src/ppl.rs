//! Bits per token as `llama-perplexity` computes them (docs/architecture.md#validation): chunks of
//! `n_ctx` tokens, the first replaced by BOS if the tokenizer adds one
//! (`tokenizer.ggml.add_bos_token`; required, since llama.cpp's default depends on the tokenizer),
//! the second half of each chunk scored.

use likely_engine::gguf::{Gguf, Value};
use likely_engine::{Model, State};

use crate::compare::log_softmax;
use crate::files::check_tokens;

/// The running perplexity over a slice's tokens, one chunk at a time.
pub struct Perplexity<'t, 'a> {
    st: Box<dyn State + 'a>,
    tokens: &'t [u32],
    n_ctx: usize,
    /// The token a chunk starts with, if the tokenizer adds one.
    bos: Option<u32>,
    done: usize,
    nll: f64,
    count: usize,
}

impl<'t, 'a> Perplexity<'t, 'a> {
    /// Over `tokens` (from `path`, for errors), with `m` loaded from `g`, in chunks of `n_ctx`.
    pub fn new(
        m: &dyn Model<'a>,
        g: &Gguf,
        path: &str,
        tokens: &'t [u32],
        n_ctx: usize,
    ) -> Result<Self, String> {
        // At 2 the scored half (from n_ctx / 2 to n_ctx - 2) is empty.
        if n_ctx < 3 {
            return Err("--ctx must be at least 3".into());
        }
        let vocab = m.cfg().vocab;
        check_tokens(path, tokens, vocab)?;
        Ok(Perplexity {
            st: m.state(n_ctx),
            tokens,
            n_ctx,
            bos: bos(g, vocab)?,
            done: 0,
            nll: 0.0,
            count: 0,
        })
    }

    /// The chunks the tokens fill.
    pub fn chunks(&self) -> usize {
        self.tokens.len() / self.n_ctx
    }

    /// Runs the next chunk and returns the perplexity over every chunk run so far (llama-perplexity's
    /// running estimate, `[c]` in its output). Panics past [`Perplexity::chunks`].
    pub fn next_chunk(&mut self) -> f64 {
        let n = self.n_ctx;
        let chunk = &self.tokens[self.done * n..(self.done + 1) * n];
        self.st.reset();
        for (j, &t) in chunk.iter().enumerate().take(n - 1) {
            let t = match self.bos {
                Some(b) if j == 0 => b,
                _ => t,
            };
            let logits = self.st.step(t);
            if j >= n / 2 {
                self.nll -= log_softmax(logits)[chunk[j + 1] as usize];
                self.count += 1;
            }
        }
        self.done += 1;
        (self.nll / self.count as f64).exp()
    }
}

/// BOS if the GGUF's tokenizer adds one.
fn bos(g: &Gguf, vocab: usize) -> Result<Option<u32>, String> {
    let add_bos = match g.get("tokenizer.ggml.add_bos_token") {
        Some(Value::Bool(b)) => *b,
        _ => {
            return Err(
                "no tokenizer.ggml.add_bos_token (llama.cpp's default depends on the tokenizer)"
                    .into(),
            );
        }
    };
    match g
        .get("tokenizer.ggml.bos_token_id")
        .and_then(|v| v.as_u64())
    {
        Some(b) if b >= vocab as u64 => Err(format!("bos_token_id {b} is outside the vocabulary")),
        Some(b) if add_bos => Ok(Some(b as u32)),
        None if add_bos => Err("add_bos_token is set but bos_token_id is missing".into()),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY: &[u8] = include_bytes!("../../testdata/tiny.gguf");

    #[test]
    fn chunks() {
        let m = likely_engine::open(TINY).unwrap();
        let g = Gguf::parse(TINY).unwrap();
        let tokens: Vec<u32> = (0..35).collect();
        let mut p = Perplexity::new(&*m, &g, "t", &tokens, 8).unwrap();
        assert_eq!(p.chunks(), 4);
        let ppl: Vec<f64> = (0..4).map(|_| p.next_chunk()).collect();
        assert!(ppl.iter().all(|&x| x.is_finite() && x > 1.0), "{ppl:?}");
        // The running estimate: chunk 1 alone, then with chunk 2.
        let mut q = Perplexity::new(&*m, &g, "t", &tokens[8..16], 8).unwrap();
        let second = q.next_chunk();
        let both = ((ppl[0].ln() + second.ln()) / 2.0).exp();
        assert!((ppl[1] - both).abs() < 1e-9 * both, "{} vs {both}", ppl[1]);
        let err = |n, t: &[u32]| Perplexity::new(&*m, &g, "t", t, n).err().unwrap();
        assert_eq!(err(2, &tokens), "--ctx must be at least 3");
        assert!(err(8, &[300]).contains("outside the vocabulary"));
    }
}
