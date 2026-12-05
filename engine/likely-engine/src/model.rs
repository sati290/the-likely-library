//! The model's shape (from the GGUF's metadata), its weights, and the Q8_0 forward pass: one token
//! per call, the KV cache appended in place (ENGINE.md, *Forward pass*, *KV cache*).

use alloc::vec;
use alloc::vec::Vec;

use crate::gguf::{Error, GGML_TYPE_F32, GGML_TYPE_Q8_0, Gguf, Q8_0_BYTES, QK, Value};
use crate::kernels::{self, Q8Vec};
use crate::math;
use crate::par::{Parallel, SyncPtr};
use crate::{Forward, State};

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

/// The Q8_0 engine: weights borrowed from the GGUF buffer, shared by every [`EngineState`] (its
/// KV cache and scratch). Never changed after loading, so any number of states can step at once.
pub struct Engine<'a> {
    cfg: Config,
    f16: Vec<f32>,
    inv_freq: Vec<f64>,
    w: Weights<'a>,
}

/// One slot of the Q8_0 engine: a KV cache for `max_ctx` positions, the position, and scratch,
/// allocated once.
pub struct EngineState {
    max_ctx: usize,
    kv: Vec<u8>,
    pos: usize,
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

impl State for EngineState {
    fn reset(&mut self) {
        self.pos = 0;
    }
    fn pos(&self) -> usize {
        self.pos
    }
    fn max_ctx(&self) -> usize {
        self.max_ctx
    }
}

/// Byte offset of position `t`'s blocks for (layer, K or V, KV head) in a cache of `max_ctx`
/// positions.
#[inline]
fn kv_at(c: &Config, max_ctx: usize, layer: usize, which: usize, head: usize, t: usize) -> usize {
    let bph = c.head_dim / QK;
    ((((layer * 2 + which) * c.n_kv_head + head) * max_ctx + t) * bph) * Q8_0_BYTES
}

impl<'a> Engine<'a> {
    /// The engine for a Q8_0 GGUF (F32 norms, every matrix Q8_0).
    pub fn new(g: &Gguf<'a>) -> Result<Self, Error> {
        let cfg = Config::from_gguf(g)?;
        Ok(Engine {
            f16: crate::f16::table(),
            inv_freq: cfg.inv_freq(),
            w: Weights::load(g, &cfg, GGML_TYPE_Q8_0)?,
            cfg,
        })
    }

    /// [`Forward::step`], calling `trace` with each intermediate tensor's llama.cpp name
    /// (`attn_norm`, `Qcur`, …, `l_out`), its layer and its values, in the order llama.cpp
    /// computes them (ENGINE.md, *Validation*).
    pub fn step_traced<'s>(
        &self,
        st: &'s mut EngineState,
        token: u32,
        par: &dyn Parallel,
        mut trace: impl FnMut(&str, usize, &[f32]),
    ) -> &'s [f32] {
        self.forward(st, token, par, &mut trace)
    }

    /// One token; `trace` sees the intermediate tensors (a no-op closure for [`Forward::step`],
    /// which compiles away).
    fn forward<'s, T: FnMut(&str, usize, &[f32])>(
        &self,
        st: &'s mut EngineState,
        token: u32,
        par: &dyn Parallel,
        trace: &mut T,
    ) -> &'s [f32] {
        assert!(st.pos < st.max_ctx, "KV cache full");
        assert!((token as usize) < self.cfg.vocab);
        let (n_layer, dim, eps) = (self.cfg.n_layer, self.cfg.dim, self.cfg.eps);
        let row_bytes = dim / QK * Q8_0_BYTES;
        let row = &self.w.embd[token as usize * row_bytes..(token as usize + 1) * row_bytes];
        for (b, blk) in row.chunks_exact(Q8_0_BYTES).enumerate() {
            let d = kernels::scale_of(blk, &self.f16);
            for j in 0..QK {
                st.x[b * QK + j] = (blk[2 + j] as i8 as f32) * d;
            }
        }
        rope_table(&self.inv_freq, st.pos, &mut st.cs);
        for l in 0..n_layer {
            self.attention(st, l, par, trace);
            let ly = &self.w.layers[l];
            kernels::rmsnorm(&st.x, &ly.ffn_norm, eps, &mut st.h);
            trace("ffn_inp", l, &st.x);
            trace("ffn_norm", l, &st.h);
            kernels::quantize(&st.h, &mut st.hq);
            kernels::matvec(ly.gate, &st.hq, &mut st.g, &self.f16, par);
            kernels::matvec(ly.up, &st.hq, &mut st.u, &self.f16, par);
            trace("ffn_gate", l, &st.g);
            trace("ffn_up", l, &st.u);
            kernels::swiglu(&st.g, &st.u, &mut st.a);
            trace("ffn_swiglu", l, &st.a);
            kernels::quantize(&st.a, &mut st.aq);
            kernels::matvec(ly.down, &st.aq, &mut st.o, &self.f16, par);
            trace("ffn_out", l, &st.o);
            for i in 0..dim {
                st.x[i] += st.o[i];
            }
            trace("l_out", l, &st.x);
        }
        kernels::rmsnorm(&st.x, &self.w.output_norm, eps, &mut st.h);
        kernels::quantize(&st.h, &mut st.hq);
        kernels::matvec(self.w.embd, &st.hq, &mut st.logits, &self.f16, par);
        st.pos += 1;
        &st.logits
    }

    fn attention<T: FnMut(&str, usize, &[f32])>(
        &self,
        st: &mut EngineState,
        l: usize,
        par: &dyn Parallel,
        trace: &mut T,
    ) {
        let c = &self.cfg;
        let (hd, bph) = (c.head_dim, c.head_dim / QK);
        let ly = &self.w.layers[l];
        kernels::rmsnorm(&st.x, &ly.attn_norm, c.eps, &mut st.h);
        kernels::quantize(&st.h, &mut st.hq);
        kernels::matvec(ly.q, &st.hq, &mut st.q, &self.f16, par);
        kernels::matvec(ly.k, &st.hq, &mut st.k, &self.f16, par);
        kernels::matvec(ly.v, &st.hq, &mut st.v, &self.f16, par);
        trace("attn_norm", l, &st.h);
        trace("Qcur", l, &st.q);
        trace("Vcur", l, &st.v);
        rope(&mut st.q, hd, &st.cs);
        rope(&mut st.k, hd, &st.cs);
        let (pos, max_ctx) = (st.pos, st.max_ctx);
        for g in 0..c.n_kv_head {
            let head = g * hd..(g + 1) * hd;
            let (kat, vat) = (
                kv_at(c, max_ctx, l, 0, g, pos),
                kv_at(c, max_ctx, l, 1, g, pos),
            );
            store_kv(&mut st.kv, kat, &st.k[head.clone()]);
            store_kv(&mut st.kv, vat, &st.v[head]);
        }
        kernels::quantize(&st.q, &mut st.qq);
        let rep = c.n_head / c.n_kv_head;
        let n = pos + 1;
        let att = SyncPtr(st.att.as_mut_ptr());
        let o = SyncPtr(st.o.as_mut_ptr());
        let scale = 1.0 / math::sqrt(hd as f32);
        let (kv, qq, f16) = (&st.kv, &st.qq, &self.f16);
        par.for_each(c.n_head, &|h| {
            let g = h / rep;
            // Safety: head h owns att[h·max_ctx..][..n] and o[h·hd..][..hd].
            let s = unsafe { core::slice::from_raw_parts_mut(att.get().add(h * max_ctx), n) };
            let oh = unsafe { core::slice::from_raw_parts_mut(o.get().add(h * hd), hd) };
            let kbytes = bph * Q8_0_BYTES;
            let kbase = kv_at(c, max_ctx, l, 0, g, 0);
            let (hq, hdq) = (&qq.q[h * hd..(h + 1) * hd], &qq.d[h * bph..(h + 1) * bph]);
            // A head's keys are a Q8_0 matrix with one row per position.
            kernels::matvec_rows(&kv[kbase..kbase + n * kbytes], hq, hdq, s, f16);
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
            let vbase = kv_at(c, max_ctx, l, 1, g, 0);
            kernels::weighted_sum_q8(oh, s, &kv[vbase..vbase + n * kbytes], f16);
        });
        trace("kqv_out", l, &st.o);
        kernels::quantize(&st.o, &mut st.hq);
        kernels::matvec(ly.o, &st.hq, &mut st.h, &self.f16, par); // h is free again
        trace("attn_out", l, &st.h);
        for i in 0..c.dim {
            st.x[i] += st.h[i];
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
    type State = EngineState;

    fn cfg(&self) -> &Config {
        &self.cfg
    }
    fn name(&self) -> &'static str {
        "Q8_0 engine"
    }
    fn state(&self, max_ctx: usize) -> EngineState {
        let cfg = &self.cfg;
        let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
        EngineState {
            max_ctx,
            kv: vec![0; cfg.n_layer * 2 * max_ctx * kvd / QK * Q8_0_BYTES],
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
        }
    }
    fn step<'s>(&self, st: &'s mut EngineState, token: u32, par: &dyn Parallel) -> &'s [f32] {
        self.forward(st, token, par, &mut |_, _, _| {})
    }
}
