//! The weights both paths share the layout of, read in place from the GGUF's bytes, which the model
//! owns (docs/decisions/0040-model-owns-its-file.md), and the helpers both forward passes use.

use alloc::vec;
use alloc::vec::Vec;

use super::Config;
use crate::Sha256;
use crate::gguf::{Error, GGML_TYPE_F32, Gguf};
use crate::math;
use crate::tokenizer::Tokenizer;

/// The GGUF's tokenizer, checked to be the model's (one entry per row of the token embedding): a
/// model whose tokenizer this engine can't read doesn't open.
pub(crate) fn tokenizer(g: &Gguf, cfg: &Config) -> Result<Tokenizer, Error> {
    let t = Tokenizer::from_gguf(g)?;
    if t.n_tokens() == cfg.vocab {
        Ok(t)
    } else {
        Err(Error::Wrong("tokenizer.ggml.tokens"))
    }
}

/// Where a tensor's data is in the file.
#[derive(Clone, Copy)]
pub(crate) struct Span {
    at: usize,
    len: usize,
}

/// A tensor's data and where it is, checked to be of type `ty` and shape `cols × rows` (ggml
/// order).
pub(crate) fn tensor<'a>(
    g: &Gguf<'a>,
    name: &str,
    ty: u32,
    cols: usize,
    rows: usize,
) -> Result<(&'a [u8], Span), Error> {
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
    let data = t
        .data
        .ok_or_else(|| err("unsupported type for this path"))?;
    let span = Span {
        at: t.offset as usize,
        len: data.len(),
    };
    Ok((data, span))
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

/// One block's weights: the norms as f32, the matrices where they are in the file (of the type
/// the path runs on: Q8_0 or F32).
pub(crate) struct Layer {
    pub attn_norm: Vec<f32>,
    pub ffn_norm: Vec<f32>,
    pub q: Span,
    pub k: Span,
    pub v: Span,
    pub o: Span,
    pub gate: Span,
    pub up: Span,
    pub down: Span,
}

/// The weights both paths share the layout of: token embedding (tied with the output), final
/// norm, and every block, the matrices of type `ty`, in the file they're read from.
pub(crate) struct Weights {
    pub file: Vec<u8>,
    pub embd: Span,
    pub output_norm: Vec<f32>,
    pub layers: Vec<Layer>,
}

impl Weights {
    /// The matrices' places in `g`, the file's parse; [`Weights::new`] then takes the file.
    pub fn load(g: &Gguf, cfg: &Config, ty: u32) -> Result<Layout, Error> {
        let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
        let m = |name: &str, cols, rows| tensor(g, name, ty, cols, rows).map(|(_, s)| s);
        let norm = |name: &str| tensor(g, name, GGML_TYPE_F32, d, 1).map(|(t, _)| f32s(t));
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
        Ok(Layout {
            embd: m("token_embd.weight", d, cfg.vocab)?,
            output_norm: norm("output_norm.weight")?,
            layers,
        })
    }

    /// The weights of `file`, laid out as `layout` (from its parse).
    pub fn new(file: Vec<u8>, layout: Layout) -> Self {
        Weights {
            file,
            embd: layout.embd,
            output_norm: layout.output_norm,
            layers: layout.layers,
        }
    }

    /// A matrix's data.
    #[inline]
    pub fn data(&self, s: Span) -> &[u8] {
        &self.file[s.at..s.at + s.len]
    }
}

/// [`Weights`] without the file: what reading its parse gives.
pub(crate) struct Layout {
    embd: Span,
    output_norm: Vec<f32>,
    layers: Vec<Layer>,
}

/// What every state made from a model shares, never changed after loading, so any number of
/// states can step at once: the shape, the weights, the tokenizer and the file's hash.
pub struct Shared {
    pub(crate) cfg: Config,
    pub(crate) inv_freq: Vec<f64>,
    pub(crate) w: Weights,
    pub(crate) tokenizer: Tokenizer,
    pub(crate) sha256: Sha256,
}
