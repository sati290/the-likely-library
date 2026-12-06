//! The model's shape, read from the GGUF's `llama.*` metadata.

use alloc::vec::Vec;

use crate::gguf::{Error, Gguf, QK, Value};
use crate::math;

/// The shape, read from `llama.*` metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub n_layer: usize,
    pub dim: usize,
    pub ffn: usize,
    pub n_head: usize,
    pub n_kv_head: usize,
    pub head_dim: usize,
    pub rope_base: f32,
    pub eps: f32,
    pub vocab: usize,
    pub ctx_train: usize,
}

impl Config {
    pub fn from_gguf(g: &Gguf) -> Result<Config, Error> {
        match g.get("general.architecture") {
            Some(Value::Str("llama")) => {}
            Some(_) => return Err(Error::Wrong("architecture (only llama)")),
            None => return Err(Error::Missing("general.architecture")),
        }
        let int = |k: &'static str| -> Result<usize, Error> {
            g.get(k)
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
                .ok_or(Error::Missing(k))
        };
        let float = |k: &'static str| g.get(k).and_then(|v| v.as_f32());
        let dim = int("llama.embedding_length")?;
        let n_head = int("llama.attention.head_count")?;
        let head_dim = int("llama.attention.key_length").unwrap_or(dim / n_head.max(1));
        let embd = g
            .tensor("token_embd.weight")
            .ok_or(Error::Missing("token_embd.weight"))?;
        let c = Config {
            n_layer: int("llama.block_count")?,
            dim,
            ffn: int("llama.feed_forward_length")?,
            n_head,
            n_kv_head: int("llama.attention.head_count_kv").unwrap_or(n_head),
            head_dim,
            rope_base: float("llama.rope.freq_base").unwrap_or(10_000.0),
            eps: float("llama.attention.layer_norm_rms_epsilon")
                .ok_or(Error::Missing("llama.attention.layer_norm_rms_epsilon"))?,
            vocab: embd.dims[1] as usize,
            ctx_train: int("llama.context_length")?,
        };
        let v_len = int("llama.attention.value_length").unwrap_or(head_dim);
        let rope = int("llama.rope.dimension_count").unwrap_or(head_dim);
        if head_dim * n_head != dim
            || v_len != head_dim
            || rope != head_dim
            || c.n_kv_head == 0
            || !n_head.is_multiple_of(c.n_kv_head)
            || !dim.is_multiple_of(QK)
            || !c.ffn.is_multiple_of(QK)
            || !head_dim.is_multiple_of(QK)
            || embd.dims[0] as usize != dim
        {
            return Err(Error::Wrong("model shape"));
        }
        if g.get("llama.rope.scaling.type")
            .is_some_and(|v| !matches!(v, Value::Str("none")))
        {
            return Err(Error::Wrong("RoPE scaling"));
        }
        Ok(c)
    }

    pub fn kv_dim(&self) -> usize {
        self.n_kv_head * self.head_dim
    }

    /// 1 / (rope_base^(2i/head_dim)) for each pair, with our own f64 `exp` and `ln`.
    pub(crate) fn inv_freq(&self) -> Vec<f64> {
        let ln_base = math::ln(self.rope_base as f64);
        (0..self.head_dim / 2)
            .map(|i| math::dexp(-((2 * i) as f64 / self.head_dim as f64) * ln_base))
            .collect()
    }
}
