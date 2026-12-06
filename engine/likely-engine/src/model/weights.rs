//! The weights both paths share the layout of, borrowed from the GGUF buffer, and the helpers both
//! forward passes use.

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use super::Config;
use crate::gguf::{Error, GGML_TYPE_F32, Gguf};
use crate::math;
use crate::tokenizer::Tokenizer;

/// The GGUF's tokenizer, checked to be the model's (one entry per row of the token embedding).
/// With the `validation` feature a tokenizer this engine can't read is `None`, so the tools can
/// still run the forward pass; without it, the model can't be opened.
pub(crate) fn tokenizer(g: &Gguf, cfg: &Config) -> Result<Option<Arc<Tokenizer>>, Error> {
    let t = Tokenizer::from_gguf(g).and_then(|t| {
        if t.n_tokens() == cfg.vocab {
            Ok(t)
        } else {
            Err(Error::Wrong("tokenizer.ggml.tokens"))
        }
    });
    match t {
        Ok(t) => Ok(Some(Arc::new(t))),
        Err(_) if cfg!(feature = "validation") => Ok(None),
        Err(e) => Err(e),
    }
}

/// A tensor's data, checked to be of type `ty` and shape `cols × rows` (ggml order).
pub(crate) fn tensor<'a>(
    g: &Gguf<'a>,
    name: &str,
    ty: u32,
    cols: usize,
    rows: usize,
) -> Result<&'a [u8], Error> {
    let err = |what| Error::Tensor(name.into(), what);
    let t = g.tensor(name).ok_or_else(|| err("missing"))?;
    if t.ty != ty {
        return Err(err("unsupported type for this path"));
    }
    let want_dims = if rows == 1 { 1 } else { 2 };
    if t.n_dims != want_dims
        || t.dims[0] as usize != cols
        || (rows > 1 && t.dims[1] as usize != rows)
    {
        return Err(err("wrong shape"));
    }
    t.data.ok_or_else(|| err("unsupported type for this path"))
}

/// Little-endian f32s from bytes, into `out`.
pub(crate) fn f32s_into(data: &[u8], out: &mut [f32]) {
    for (x, b) in out.iter_mut().zip(data.chunks_exact(4)) {
        *x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    }
}

pub(crate) fn f32s(data: &[u8]) -> Vec<f32> {
    let mut out = vec![0.0; data.len() / 4];
    f32s_into(data, &mut out);
    out
}

/// Per-token RoPE: `(cos θ_i, sin θ_i)` as f32 for θ_i = pos × inv_freq_i, in f64.
pub(crate) fn rope_table(inv_freq: &[f64], pos: usize, out: &mut [(f32, f32)]) {
    for (i, &f) in inv_freq.iter().enumerate() {
        let (s, c) = math::sin_cos(pos as f64 * f);
        out[i] = (c as f32, s as f32);
    }
}

/// Rotates adjacent pairs `(2i, 2i+1)` of each head (llama.cpp's normal mode).
pub(crate) fn rope(x: &mut [f32], head_dim: usize, cs: &[(f32, f32)]) {
    for head in x.chunks_exact_mut(head_dim) {
        for (i, &(c, s)) in cs.iter().enumerate() {
            let (x0, x1) = (head[2 * i], head[2 * i + 1]);
            head[2 * i] = x0 * c - x1 * s;
            head[2 * i + 1] = x0 * s + x1 * c;
        }
    }
}

/// One block's weights: the norms as f32, the matrices borrowed from the GGUF buffer (of the type
/// the path runs on: Q8_0 or F32).
pub(crate) struct Layer<'a> {
    pub attn_norm: Vec<f32>,
    pub ffn_norm: Vec<f32>,
    pub q: &'a [u8],
    pub k: &'a [u8],
    pub v: &'a [u8],
    pub o: &'a [u8],
    pub gate: &'a [u8],
    pub up: &'a [u8],
    pub down: &'a [u8],
}

/// The weights both paths share the layout of: token embedding (tied with the output), final
/// norm, and every block, the matrices of type `ty`.
pub(crate) struct Weights<'a> {
    pub embd: &'a [u8],
    pub output_norm: Vec<f32>,
    pub layers: Vec<Layer<'a>>,
}

impl<'a> Weights<'a> {
    pub fn load(g: &Gguf<'a>, cfg: &Config, ty: u32) -> Result<Self, Error> {
        let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
        let m = |name: &str, cols, rows| tensor(g, name, ty, cols, rows);
        let norm = |name: &str| tensor(g, name, GGML_TYPE_F32, d, 1).map(f32s);
        let mut layers = Vec::with_capacity(cfg.n_layer);
        for l in 0..cfg.n_layer {
            let n = |s: &str| alloc::format!("blk.{l}.{s}.weight");
            layers.push(Layer {
                attn_norm: norm(&n("attn_norm"))?,
                ffn_norm: norm(&n("ffn_norm"))?,
                q: m(&n("attn_q"), d, d)?,
                k: m(&n("attn_k"), d, kvd)?,
                v: m(&n("attn_v"), d, kvd)?,
                o: m(&n("attn_output"), d, d)?,
                gate: m(&n("ffn_gate"), d, f)?,
                up: m(&n("ffn_up"), d, f)?,
                down: m(&n("ffn_down"), f, d)?,
            });
        }
        if g.tensor("output.weight").is_some() {
            return Err(Error::Wrong(
                "output.weight (only a tied embedding is supported)",
            ));
        }
        Ok(Weights {
            embd: m("token_embd.weight", d, cfg.vocab)?,
            output_norm: norm("output_norm.weight")?,
            layers,
        })
    }
}
