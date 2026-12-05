//! The model's shape (from the GGUF's metadata), its weights, and the Q8_0 forward pass: one token
//! per call, the KV cache appended in place (ENGINE.md, *Forward pass*, *KV cache*).

use alloc::vec;
use alloc::vec::Vec;

use crate::gguf::{Error, GGML_TYPE_F32, GGML_TYPE_Q8_0, Gguf, Q8_0_BYTES, QK, Value};
use crate::kernels::{self, Q8Vec};
use crate::math;
use crate::par::{Parallel, SyncPtr};
use crate::{Forward, Trace};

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

pub(crate) fn f32s(data: &[u8]) -> Vec<f32> {
    data.chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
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

/// Calls the trace, if there is one.
#[inline]
pub(crate) fn emit(trace: &mut Option<Trace>, name: &str, layer: usize, x: &[f32]) {
    if let Some(t) = trace {
        t(name, layer, x);
    }
}

/// The Q8_0 engine: weights borrowed from the GGUF buffer, plus one KV slot and scratch,
/// allocated once.
pub struct Engine<'a> {
    cfg: Config,
    max_ctx: usize,
    f16: Vec<f32>,
    inv_freq: Vec<f64>,
    w: Weights<'a>,
    kv: Vec<u8>,
    pos: usize,
    // Scratch.
    x: Vec<f32>,
    h: Vec<f32>,
    hq: Q8Vec,
    q: Vec<f32>,
    qq: Q8Vec,
    k: Vec<f32>,
    v: Vec<f32>,
    /// Attention scores: `max_ctx` per head.
    att: Vec<f32>,
    o: Vec<f32>,
    g: Vec<f32>,
    u: Vec<f32>,
    a: Vec<f32>,
    aq: Q8Vec,
    cs: Vec<(f32, f32)>,
    logits: Vec<f32>,
}

impl<'a> Engine<'a> {
    /// The engine for a Q8_0 GGUF (F32 norms, every matrix Q8_0), with a KV cache for `max_ctx`
    /// positions.
    pub fn new(g: &Gguf<'a>, max_ctx: usize) -> Result<Self, Error> {
        let cfg = Config::from_gguf(g)?;
        let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
        let kv_bytes = cfg.n_layer * 2 * max_ctx * kvd / QK * Q8_0_BYTES;
        Ok(Engine {
            max_ctx,
            f16: crate::f16::table(),
            inv_freq: cfg.inv_freq(),
            w: Weights::load(g, &cfg, GGML_TYPE_Q8_0)?,
            kv: vec![0; kv_bytes],
            pos: 0,
            x: vec![0.0; d],
            h: vec![0.0; d],
            hq: Q8Vec::new(d),
            q: vec![0.0; d],
            qq: Q8Vec::new(d),
            k: vec![0.0; kvd],
            v: vec![0.0; kvd],
            att: vec![0.0; cfg.n_head * max_ctx],
            o: vec![0.0; d],
            g: vec![0.0; f],
            u: vec![0.0; f],
            a: vec![0.0; f],
            aq: Q8Vec::new(f),
            cs: vec![(0.0, 0.0); cfg.head_dim / 2],
            logits: vec![0.0; cfg.vocab],
            cfg,
        })
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn max_ctx(&self) -> usize {
        self.max_ctx
    }

    /// [`Forward::step`], calling `trace` with llama.cpp's tensor names (`attn_norm`, `Qcur`, …,
    /// `l_out`), the layer and the values, in the order llama.cpp computes them (ENGINE.md,
    /// *Validation*).
    pub fn step_traced(&mut self, token: u32, par: &dyn Parallel, trace: Trace) -> &[f32] {
        self.forward(token, par, Some(trace))
    }

    /// Byte offset of position `t`'s blocks for (layer, K or V, KV head).
    #[inline]
    fn kv_at(&self, layer: usize, which: usize, head: usize, t: usize) -> usize {
        let bph = self.cfg.head_dim / QK;
        ((((layer * 2 + which) * self.cfg.n_kv_head + head) * self.max_ctx + t) * bph) * Q8_0_BYTES
    }

    fn forward(&mut self, token: u32, par: &dyn Parallel, mut trace: Option<Trace>) -> &[f32] {
        assert!(self.pos < self.max_ctx, "KV cache full");
        assert!((token as usize) < self.cfg.vocab);
        let (n_layer, dim, eps) = (self.cfg.n_layer, self.cfg.dim, self.cfg.eps);
        let row_bytes = dim / QK * Q8_0_BYTES;
        let row = &self.w.embd[token as usize * row_bytes..(token as usize + 1) * row_bytes];
        for (b, blk) in row.chunks_exact(Q8_0_BYTES).enumerate() {
            let d = kernels::scale_of(blk, &self.f16);
            for j in 0..QK {
                self.x[b * QK + j] = (blk[2 + j] as i8 as f32) * d;
            }
        }
        rope_table(&self.inv_freq, self.pos, &mut self.cs);
        for l in 0..n_layer {
            self.attention(l, par, &mut trace);
            let ly = &self.w.layers[l];
            kernels::rmsnorm(&self.x, &ly.ffn_norm, eps, &mut self.h);
            kernels::quantize(&self.h, &mut self.hq);
            kernels::matvec(ly.gate, &self.hq, &mut self.g, &self.f16, par);
            kernels::matvec(ly.up, &self.hq, &mut self.u, &self.f16, par);
            kernels::swiglu(&self.g, &self.u, &mut self.a);
            kernels::quantize(&self.a, &mut self.aq);
            kernels::matvec(ly.down, &self.aq, &mut self.o, &self.f16, par);
            if trace.is_some() {
                emit(&mut trace, "ffn_inp", l, &self.x);
                emit(&mut trace, "ffn_norm", l, &self.h);
                emit(&mut trace, "ffn_gate", l, &self.g);
                emit(&mut trace, "ffn_up", l, &self.u);
                emit(&mut trace, "ffn_swiglu", l, &self.a);
                emit(&mut trace, "ffn_out", l, &self.o);
            }
            for i in 0..dim {
                self.x[i] += self.o[i];
            }
            emit(&mut trace, "l_out", l, &self.x);
        }
        kernels::rmsnorm(&self.x, &self.w.output_norm, eps, &mut self.h);
        kernels::quantize(&self.h, &mut self.hq);
        kernels::matvec(self.w.embd, &self.hq, &mut self.logits, &self.f16, par);
        self.pos += 1;
        &self.logits
    }

    fn attention(&mut self, l: usize, par: &dyn Parallel, trace: &mut Option<Trace>) {
        let c = &self.cfg;
        let (hd, bph) = (c.head_dim, c.head_dim / QK);
        let ly = &self.w.layers[l];
        kernels::rmsnorm(&self.x, &ly.attn_norm, c.eps, &mut self.h);
        kernels::quantize(&self.h, &mut self.hq);
        kernels::matvec(ly.q, &self.hq, &mut self.q, &self.f16, par);
        kernels::matvec(ly.k, &self.hq, &mut self.k, &self.f16, par);
        kernels::matvec(ly.v, &self.hq, &mut self.v, &self.f16, par);
        if trace.is_some() {
            emit(trace, "attn_norm", l, &self.h);
            emit(trace, "Qcur", l, &self.q);
            emit(trace, "Vcur", l, &self.v);
        }
        rope(&mut self.q, hd, &self.cs);
        rope(&mut self.k, hd, &self.cs);
        let pos = self.pos;
        for g in 0..c.n_kv_head {
            let head = g * hd..(g + 1) * hd;
            let (kat, vat) = (self.kv_at(l, 0, g, pos), self.kv_at(l, 1, g, pos));
            store_kv(&mut self.kv, kat, &self.k[head.clone()]);
            store_kv(&mut self.kv, vat, &self.v[head]);
        }
        kernels::quantize(&self.q, &mut self.qq);
        let c = &self.cfg;
        let rep = c.n_head / c.n_kv_head;
        let n = pos + 1;
        let max_ctx = self.max_ctx;
        let att = SyncPtr(self.att.as_mut_ptr());
        let o = SyncPtr(self.o.as_mut_ptr());
        let scale = 1.0 / math::sqrt(hd as f32);
        let this = &*self;
        par.for_each(c.n_head, &|h| {
            let g = h / rep;
            // Safety: head h owns att[h·max_ctx..][..n] and o[h·hd..][..hd].
            let s = unsafe { core::slice::from_raw_parts_mut(att.get().add(h * max_ctx), n) };
            let oh = unsafe { core::slice::from_raw_parts_mut(o.get().add(h * hd), hd) };
            let kbytes = bph * Q8_0_BYTES;
            let kbase = this.kv_at(l, 0, g, 0);
            let (qq, qd) = (
                &this.qq.q[h * hd..(h + 1) * hd],
                &this.qq.d[h * bph..(h + 1) * bph],
            );
            // A head's keys are a Q8_0 matrix with one row per position.
            kernels::matvec_rows(&this.kv[kbase..kbase + n * kbytes], qq, qd, s, &this.f16);
            for st in s.iter_mut() {
                *st *= scale;
            }
            let mut m = f32::NEG_INFINITY;
            for &v in s.iter() {
                if v > m {
                    m = v;
                }
            }
            let sum = kernels::exp_sub_sum(s, m);
            for st in s.iter_mut() {
                *st /= sum;
            }
            let vbase = this.kv_at(l, 1, g, 0);
            kernels::weighted_sum_q8(oh, s, &this.kv[vbase..vbase + n * kbytes], &this.f16);
        });
        kernels::quantize(&self.o, &mut self.hq);
        let ly = &self.w.layers[l];
        let out = &mut self.h; // h is free again
        kernels::matvec(ly.o, &self.hq, out, &self.f16, par);
        if trace.is_some() {
            emit(trace, "kqv_out", l, &self.o);
            emit(trace, "attn_out", l, &self.h);
        }
        for i in 0..self.cfg.dim {
            self.x[i] += self.h[i];
        }
    }
}

/// Quantizes one KV head's vector into its Q8_0 blocks at byte `at` of the cache.
fn store_kv(kv: &mut [u8], at: usize, x: &[f32]) {
    for (b, xb) in x.chunks_exact(QK).enumerate() {
        kernels::quantize_block(xb, &mut kv[at + b * Q8_0_BYTES..at + (b + 1) * Q8_0_BYTES]);
    }
}

impl Forward for Engine<'_> {
    fn cfg(&self) -> &Config {
        &self.cfg
    }
    fn step(&mut self, token: u32, par: &dyn Parallel) -> &[f32] {
        self.forward(token, par, None)
    }
    fn reset(&mut self) {
        self.pos = 0;
    }
}
