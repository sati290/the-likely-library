//! The F32 forward pass (native only, F32 GGUF): the Q8_0 path's steps with no quantization
//! anywhere, plain f32 matvecs and an f32 KV cache. It proves the architecture (RoPE mode, GQA
//! mapping, norms) against llama.cpp before quantization enters.

use alloc::vec;
use alloc::vec::Vec;

use super::State;
use super::f32_model::{F32Model, F32Weights};
use super::sealed::SealedState;
use super::weights::{f32s_into, rope, rope_table};
use crate::kernels;
use crate::math;
use crate::par::Parallel;
use crate::tokenizer::Tokenizer;

/// One document's F32 forward pass: its model, KV cache, position and scratch.
pub(crate) struct F32State<'a> {
    model: F32Model<'a>,
    buf: Buffers,
}

/// An F32 state's buffers: its KV cache, position and scratch, allocated once.
struct Buffers {
    max_ctx: usize,
    /// `[layer][K|V][position][kv_dim]`.
    kv: Vec<f32>,
    pos: usize,
    x: Vec<f32>,
    h: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    /// Attention scores for one head.
    s: Vec<f32>,
    o: Vec<f32>,
    tmp: Vec<f32>,
    g: Vec<f32>,
    u: Vec<f32>,
    a: Vec<f32>,
    cs: Vec<(f32, f32)>,
    logits: Vec<f32>,
}

impl<'a> F32State<'a> {
    /// A state at position 0 with a KV cache for `max_ctx` positions, allocated here, once; a batch
    /// of up to `batch` tokens runs one token at a time.
    pub fn new(model: F32Model<'a>, max_ctx: usize, batch: usize) -> Self {
        assert!(batch >= 1);
        let buf = {
            let cfg = &model.0.cfg;
            let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
            Buffers {
                max_ctx,
                kv: vec![0.0; cfg.n_layer * 2 * max_ctx * kvd],
                pos: 0,
                x: vec![0.0; d],
                h: vec![0.0; d],
                q: vec![0.0; d],
                k: vec![0.0; kvd],
                v: vec![0.0; kvd],
                s: vec![0.0; max_ctx],
                o: vec![0.0; d],
                tmp: vec![0.0; d],
                g: vec![0.0; f],
                u: vec![0.0; f],
                a: vec![0.0; f],
                cs: vec![(0.0, 0.0); cfg.head_dim / 2],
                logits: vec![0.0; cfg.vocab * batch],
            }
        };
        F32State { model, buf }
    }
}

impl SealedState for F32State<'_> {
    fn tokenizer(&self) -> Option<&Tokenizer> {
        self.model.0.tokenizer.as_deref()
    }
}

impl State for F32State<'_> {
    fn batch(&self) -> usize {
        self.buf.logits.len() / self.model.0.cfg.vocab
    }

    fn step_batch(&mut self, tokens: &[u32], par: &dyn Parallel) -> &[f32] {
        let vocab = self.model.0.cfg.vocab;
        assert!(!tokens.is_empty() && tokens.len() * vocab <= self.buf.logits.len());
        for (i, &t) in tokens.iter().enumerate() {
            self.model.0.forward(&mut self.buf, t, par, i * vocab);
        }
        &self.buf.logits[..tokens.len() * vocab]
    }

    fn reset(&mut self) {
        self.buf.pos = 0;
    }
}

impl F32Weights<'_> {
    /// One token at the buffers' next position: the logits for the one after it, into the logits
    /// buffer at `out`.
    fn forward(&self, st: &mut Buffers, token: u32, par: &dyn Parallel, out: usize) {
        assert!(st.pos < st.max_ctx, "KV cache full");
        assert!((token as usize) < self.cfg.vocab);
        let c = &self.cfg;
        let (d, kvd, hd, eps) = (c.dim, c.kv_dim(), c.head_dim, c.eps);
        let (n_head, rep) = (c.n_head, c.n_head / c.n_kv_head);
        let row = &self.w.embd[token as usize * d * 4..(token as usize + 1) * d * 4];
        f32s_into(row, &mut st.x);
        rope_table(&self.inv_freq, st.pos, &mut st.cs);
        let n = st.pos + 1;
        let scale = 1.0 / math::sqrt(hd as f32);
        for (l, ly) in self.w.layers.iter().enumerate() {
            kernels::rmsnorm(&st.x, &ly.attn_norm, eps, &mut st.h);
            kernels::matvec_f32(ly.q, &st.h, &mut st.q, par);
            kernels::matvec_f32(ly.k, &st.h, &mut st.k, par);
            kernels::matvec_f32(ly.v, &st.h, &mut st.v, par);
            rope(&mut st.q, hd, &st.cs);
            rope(&mut st.k, hd, &st.cs);
            let kb = (l * 2) * st.max_ctx * kvd;
            let vb = (l * 2 + 1) * st.max_ctx * kvd;
            st.kv[kb + st.pos * kvd..kb + n * kvd].copy_from_slice(&st.k);
            st.kv[vb + st.pos * kvd..vb + n * kvd].copy_from_slice(&st.v);
            let s = &mut st.s[..n];
            for head in 0..n_head {
                let off = (head / rep) * hd;
                let qh = &st.q[head * hd..(head + 1) * hd];
                for (t, sc) in s.iter_mut().enumerate() {
                    let kt = &st.kv[kb + t * kvd + off..kb + t * kvd + off + hd];
                    let mut dot = 0.0f32;
                    for j in 0..hd {
                        dot += qh[j] * kt[j];
                    }
                    *sc = dot * scale;
                }
                let m = s
                    .iter()
                    .fold(f32::NEG_INFINITY, |m, &v| if v > m { v } else { m });
                let sum = kernels::exp_sub_sum(s, m);
                let oh = &mut st.o[head * hd..(head + 1) * hd];
                oh.fill(0.0);
                for (t, &e) in s.iter().enumerate() {
                    let w = e / sum;
                    let vt = &st.kv[vb + t * kvd + off..vb + t * kvd + off + hd];
                    for j in 0..hd {
                        oh[j] += w * vt[j];
                    }
                }
            }
            kernels::matvec_f32(ly.o, &st.o, &mut st.tmp, par);
            for i in 0..d {
                st.x[i] += st.tmp[i];
            }
            kernels::rmsnorm(&st.x, &ly.ffn_norm, eps, &mut st.h);
            kernels::matvec_f32(ly.gate, &st.h, &mut st.g, par);
            kernels::matvec_f32(ly.up, &st.h, &mut st.u, par);
            kernels::swiglu(&st.g, &st.u, &mut st.a);
            kernels::matvec_f32(ly.down, &st.a, &mut st.tmp, par);
            for i in 0..d {
                st.x[i] += st.tmp[i];
            }
        }
        kernels::rmsnorm(&st.x, &self.w.output_norm, eps, &mut st.h);
        let logits = &mut st.logits[out..out + self.cfg.vocab];
        kernels::matvec_f32(self.w.embd, &st.h, logits, par);
        st.pos += 1;
    }
}
