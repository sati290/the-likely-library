//! The Q8_0 forward pass: one token per call, the KV cache appended in place (docs/spec/engine.md#forward-pass,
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
use crate::par::{Parallel, SyncPtr};
use crate::tokenizer::Tokenizer;

/// A Q8_0 state's buffers: a KV cache for `max_ctx` positions, the position, and scratch, allocated
/// once.
struct Buffers {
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

/// Byte offset of position `t`'s blocks for (layer, K or V, KV head) in a cache of `max_ctx`
/// positions.
#[inline]
fn kv_at(c: &Config, max_ctx: usize, layer: usize, which: usize, head: usize, t: usize) -> usize {
    let bph = c.head_dim / QK;
    ((((layer * 2 + which) * c.n_kv_head + head) * max_ctx + t) * bph) * Q8_0_BYTES
}

impl Q8Weights<'_> {
    /// One token; `trace` sees the intermediate tensors (a no-op closure for [`State::step`], which
    /// compiles away).
    fn forward<'s, T: FnMut(&str, usize, &[f32])>(
        &self,
        st: &'s mut Buffers,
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
        st: &mut Buffers,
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

/// One document's Q8_0 forward pass: its model, KV cache, position and scratch.
pub(crate) struct Q8State<'a> {
    model: Q8Model<'a>,
    buf: Buffers,
}

impl<'a> Q8State<'a> {
    /// A state at position 0 with a KV cache for `max_ctx` positions, allocated here, once.
    pub fn new(model: Q8Model<'a>, max_ctx: usize) -> Self {
        let buf = {
            let cfg = &model.0.cfg;
            let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
            Buffers {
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
    fn step(&mut self, token: u32, par: &dyn Parallel) -> &[f32] {
        self.model
            .0
            .forward(&mut self.buf, token, par, &mut |_, _, _| {})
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
                .forward(&mut self.buf, token, par, &mut |n, l, x| trace(n, l, x)),
        )
    }
}
