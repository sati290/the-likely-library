//! The Q8_0 forward pass: a batch of tokens per call (one, unless finding), the KV cache appended in place (docs/spec/engine.md#forward-pass,
//! docs/spec/engine.md#kv-cache).

use alloc::vec;
use alloc::vec::Vec;

use super::q8_model::{Q8Model, Q8Weights};
use super::sealed::SealedState;
use super::weights::{rope, rope_table};
use super::{Config, State};
use crate::gguf::{Q8_0_BYTES, QK};
use crate::kernels::{self, Q8Vec};
use crate::math;
use crate::par::Parallel;
use crate::tokenizer::Tokenizer;

/// A Q8_0 state's buffers: a KV cache for `max_ctx` positions, the position, and scratch for
/// `batch` tokens at once (one row per token), allocated once.
struct Buffers {
    max_ctx: usize,
    batch: usize,
    kv: Vec<u8>,
    pos: usize,
    x: Vec<f32>,
    h: Vec<f32>,
    hq: Q8Vec,
    q: Vec<f32>,
    qq: Q8Vec,
    k: Vec<f32>,
    v: Vec<f32>,
    /// Attention scores for one token: `max_ctx` per head.
    att: Vec<f32>,
    o: Vec<f32>,
    g: Vec<f32>,
    u: Vec<f32>,
    a: Vec<f32>,
    aq: Q8Vec,
    /// Each token's RoPE table.
    cs: Vec<(f32, f32)>,
    logits: Vec<f32>,
}

/// Byte offset of position `t`'s blocks for (layer, K or V, KV head) in a cache of `max_ctx`
/// positions.
#[inline]
fn kv_at(c: &Config, max_ctx: usize, layer: usize, which: usize, head: usize, t: usize) -> usize {
    let bph = c.head_dim / QK;
    ((((layer * 2 + which) * c.n_kv_head + head) * max_ctx + t) * bph) * Q8_0_BYTES
}

impl Q8Weights<'_> {
    /// A batch of tokens at the next positions, each as a one-token step would run it
    /// (docs/spec/editions.md#determinism-rules): every row-wise operation per token, the matrix
    /// multiplies batched, attention token by token after the batch's K and V are stored. Returns
    /// each token's logits, one row per token. `trace` sees the intermediate tensors, every token's
    /// rows (a no-op closure for [`State::step_batch`], which compiles away).
    fn forward<'s, T: FnMut(&str, usize, &[f32])>(
        &self,
        st: &'s mut Buffers,
        tokens: &[u32],
        par: &dyn Parallel,
        trace: &mut T,
    ) -> &'s [f32] {
        let n = tokens.len();
        assert!(n >= 1 && n <= st.batch, "batch of {n}");
        assert!(st.pos + n <= st.max_ctx, "KV cache full");
        let c = &self.cfg;
        let (n_layer, dim, ffn, eps) = (c.n_layer, c.dim, c.ffn, c.eps);
        let row_bytes = dim / QK * Q8_0_BYTES;
        let half = c.head_dim / 2;
        for (i, &token) in tokens.iter().enumerate() {
            assert!((token as usize) < c.vocab);
            let row = &self.w.embd[token as usize * row_bytes..(token as usize + 1) * row_bytes];
            let x = &mut st.x[i * dim..(i + 1) * dim];
            for (b, blk) in row.chunks_exact(Q8_0_BYTES).enumerate() {
                let d = kernels::scale_of(blk, &self.f16);
                for j in 0..QK {
                    x[b * QK + j] = (blk[2 + j] as i8 as f32) * d;
                }
            }
            rope_table(
                &self.inv_freq,
                st.pos + i,
                &mut st.cs[i * half..(i + 1) * half],
            );
        }
        let (nd, nf) = (n * dim, n * ffn);
        for l in 0..n_layer {
            self.attention(st, n, l, par, trace);
            let ly = &self.w.layers[l];
            rmsnorm_rows(&st.x[..nd], &ly.ffn_norm, eps, &mut st.h[..nd]);
            trace("ffn_inp", l, &st.x[..nd]);
            trace("ffn_norm", l, &st.h[..nd]);
            kernels::quantize(&st.h[..nd], &mut st.hq);
            kernels::matmul(ly.gate, ffn, &st.hq, n, &mut st.g, &self.f16, par);
            kernels::matmul(ly.up, ffn, &st.hq, n, &mut st.u, &self.f16, par);
            trace("ffn_gate", l, &st.g[..nf]);
            trace("ffn_up", l, &st.u[..nf]);
            kernels::swiglu(&st.g[..nf], &st.u[..nf], &mut st.a[..nf]);
            trace("ffn_swiglu", l, &st.a[..nf]);
            kernels::quantize(&st.a[..nf], &mut st.aq);
            kernels::matmul(ly.down, dim, &st.aq, n, &mut st.o, &self.f16, par);
            trace("ffn_out", l, &st.o[..nd]);
            for i in 0..nd {
                st.x[i] += st.o[i];
            }
            trace("l_out", l, &st.x[..nd]);
        }
        rmsnorm_rows(&st.x[..nd], &self.w.output_norm, eps, &mut st.h[..nd]);
        kernels::quantize(&st.h[..nd], &mut st.hq);
        kernels::matmul(
            self.w.embd,
            c.vocab,
            &st.hq,
            n,
            &mut st.logits,
            &self.f16,
            par,
        );
        st.pos += n;
        &st.logits[..n * c.vocab]
    }

    fn attention<T: FnMut(&str, usize, &[f32])>(
        &self,
        st: &mut Buffers,
        n: usize,
        l: usize,
        par: &dyn Parallel,
        trace: &mut T,
    ) {
        let c = &self.cfg;
        let (dim, kvd, hd, bph) = (c.dim, c.kv_dim(), c.head_dim, c.head_dim / QK);
        let (nd, half) = (n * dim, hd / 2);
        let ly = &self.w.layers[l];
        rmsnorm_rows(&st.x[..nd], &ly.attn_norm, c.eps, &mut st.h[..nd]);
        kernels::quantize(&st.h[..nd], &mut st.hq);
        kernels::matmul(ly.q, dim, &st.hq, n, &mut st.q, &self.f16, par);
        kernels::matmul(ly.k, kvd, &st.hq, n, &mut st.k, &self.f16, par);
        kernels::matmul(ly.v, kvd, &st.hq, n, &mut st.v, &self.f16, par);
        trace("attn_norm", l, &st.h[..nd]);
        trace("Qcur", l, &st.q[..nd]);
        trace("Vcur", l, &st.v[..n * kvd]);
        let max_ctx = st.max_ctx;
        // Every token's K and V into the cache first: token i then reads positions 0..=pos + i,
        // the bytes a one-token step would read.
        for i in 0..n {
            let cs = &st.cs[i * half..(i + 1) * half];
            rope(&mut st.q[i * dim..(i + 1) * dim], hd, cs);
            rope(&mut st.k[i * kvd..(i + 1) * kvd], hd, cs);
            for g in 0..c.n_kv_head {
                let head = i * kvd + g * hd..i * kvd + (g + 1) * hd;
                let (kat, vat) = (
                    kv_at(c, max_ctx, l, 0, g, st.pos + i),
                    kv_at(c, max_ctx, l, 1, g, st.pos + i),
                );
                store_kv(&mut st.kv, kat, &st.k[head.clone()]);
                store_kv(&mut st.kv, vat, &st.v[head]);
            }
        }
        kernels::quantize(&st.q[..nd], &mut st.qq);
        let rep = c.n_head / c.n_kv_head;
        let scale = 1.0 / math::sqrt(hd as f32);
        let kbytes = bph * Q8_0_BYTES;
        let (pos, qq, kv, f16) = (st.pos, &st.qq, &st.kv, &self.f16);
        // Head h's job: its scores att[h·max_ctx..][..max_ctx], then each token's o[h·hd..][..hd].
        let mut parts: Vec<&mut [f32]> = (0..c.n_head * (n + 1))
            .map(|_| Default::default())
            .collect();
        for (h, s) in st.att.chunks_exact_mut(max_ctx).enumerate() {
            parts[h * (n + 1)] = s;
        }
        for (i, oi) in st.o[..nd].chunks_exact_mut(dim).enumerate() {
            for (h, oh) in oi.chunks_exact_mut(hd).enumerate() {
                parts[h * (n + 1) + 1 + i] = oh;
            }
        }
        // Each head runs the batch's tokens in turn, its keys and values staying in cache.
        par.for_each(&mut parts, n + 1, &|h, p| {
            let g = h / rep;
            let (kbase, vbase) = (kv_at(c, max_ctx, l, 0, g, 0), kv_at(c, max_ctx, l, 1, g, 0));
            let (att, os) = p.split_first_mut().unwrap();
            for (i, oh) in os.iter_mut().enumerate() {
                let len = pos + i + 1;
                let s = &mut att[..len];
                let q = i * dim + h * hd;
                let (hq, hdq) = (&qq.q[q..q + hd], &qq.d[q / QK..q / QK + bph]);
                // A head's keys are a Q8_0 matrix with one row per position.
                kernels::matvec_rows(&kv[kbase..kbase + len * kbytes], hq, hdq, s, f16);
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
                kernels::weighted_sum_q8(oh, s, &kv[vbase..vbase + len * kbytes], f16);
            }
        });
        trace("kqv_out", l, &st.o[..nd]);
        kernels::quantize(&st.o[..nd], &mut st.hq);
        kernels::matmul(ly.o, dim, &st.hq, n, &mut st.h, &self.f16, par); // h is free again
        trace("attn_out", l, &st.h[..nd]);
        for i in 0..nd {
            st.x[i] += st.h[i];
        }
    }
}

/// RMSNorm of each token's row.
fn rmsnorm_rows(x: &[f32], weight: &[f32], eps: f32, out: &mut [f32]) {
    let d = weight.len();
    for (xr, or) in x.chunks_exact(d).zip(out.chunks_exact_mut(d)) {
        kernels::rmsnorm(xr, weight, eps, or);
    }
}

/// Quantizes one KV head's vector into its Q8_0 blocks at byte `at` of the cache.
fn store_kv(kv: &mut [u8], at: usize, x: &[f32]) {
    for (b, xb) in x.chunks_exact(QK).enumerate() {
        kernels::quantize_block(xb, &mut kv[at + b * Q8_0_BYTES..at + (b + 1) * Q8_0_BYTES]);
    }
}

/// One document's Q8_0 forward pass: its model, KV cache, position and scratch.
pub(crate) struct Q8State<'a> {
    model: Q8Model<'a>,
    buf: Buffers,
}

impl<'a> Q8State<'a> {
    /// A state at position 0 with a KV cache for `max_ctx` positions and scratch for `batch`
    /// tokens at once, allocated here, once.
    pub fn new(model: Q8Model<'a>, max_ctx: usize, batch: usize) -> Self {
        assert!(batch >= 1);
        let buf = {
            let cfg = &model.0.cfg;
            let (d, kvd, f) = (cfg.dim * batch, cfg.kv_dim() * batch, cfg.ffn * batch);
            Buffers {
                max_ctx,
                batch,
                kv: vec![0; cfg.n_layer * 2 * max_ctx * cfg.kv_dim() / QK * Q8_0_BYTES],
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
                cs: vec![(0.0, 0.0); cfg.head_dim / 2 * batch],
                logits: vec![0.0; cfg.vocab * batch],
            }
        };
        Q8State { model, buf }
    }
}

impl SealedState for Q8State<'_> {
    fn tokenizer(&self) -> Option<&Tokenizer> {
        self.model.0.tokenizer.as_deref()
    }
}

impl State for Q8State<'_> {
    fn batch(&self) -> usize {
        self.buf.batch
    }

    fn step_batch(&mut self, tokens: &[u32], par: &dyn Parallel) -> &[f32] {
        self.model
            .0
            .forward(&mut self.buf, tokens, par, &mut |_, _, _| {})
    }

    fn reset(&mut self) {
        self.buf.pos = 0;
    }

    /// The intermediate tensors under their llama.cpp names (`attn_norm`, `Qcur`, …, `l_out`), in
    /// the order llama.cpp computes them (docs/spec/validation.md).
    #[cfg(feature = "validation")]
    fn step_traced(
        &mut self,
        token: u32,
        par: &dyn Parallel,
        trace: &mut dyn FnMut(&str, usize, &[f32]),
    ) -> Option<&[f32]> {
        Some(
            self.model
                .0
                .forward(&mut self.buf, &[token], par, &mut |n, l, x| trace(n, l, x)),
        )
    }
}
