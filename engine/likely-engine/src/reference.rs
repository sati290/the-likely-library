//! The f32 reference path (native only, F32 GGUF): the Q8_0 path's steps with no quantization
//! anywhere, plain f32 matvecs and an f32 KV cache. It proves the architecture (RoPE mode, GQA
//! mapping, norms) against llama.cpp before quantization enters.

use alloc::vec;
use alloc::vec::Vec;

use crate::Forward;
use crate::gguf::{Error, GGML_TYPE_F32, Gguf};
use crate::kernels;
use crate::math;
use crate::model::{Config, Weights, rope, rope_table};
use crate::par::Parallel;

pub struct Reference<'a> {
    cfg: Config,
    max_ctx: usize,
    inv_freq: Vec<f64>,
    w: Weights<'a>,
    /// `[layer][K|V][position][kv_dim]`.
    kv: Vec<f32>,
    pos: usize,
    // Scratch.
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

impl<'a> Reference<'a> {
    pub fn new(g: &Gguf<'a>, max_ctx: usize) -> Result<Self, Error> {
        let cfg = Config::from_gguf(g)?;
        let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
        Ok(Reference {
            max_ctx,
            inv_freq: cfg.inv_freq(),
            w: Weights::load(g, &cfg, GGML_TYPE_F32)?,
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
            logits: vec![0.0; cfg.vocab],
            cfg,
        })
    }
}

impl Forward for Reference<'_> {
    fn cfg(&self) -> &Config {
        &self.cfg
    }

    fn reset(&mut self) {
        self.pos = 0;
    }

    fn step(&mut self, token: u32, par: &dyn Parallel) -> &[f32] {
        assert!(self.pos < self.max_ctx, "KV cache full");
        assert!((token as usize) < self.cfg.vocab);
        let c = &self.cfg;
        let (d, kvd, hd, eps) = (c.dim, c.kv_dim(), c.head_dim, c.eps);
        let (n_head, rep) = (c.n_head, c.n_head / c.n_kv_head);
        let row = &self.w.embd[token as usize * d * 4..(token as usize + 1) * d * 4];
        for (x, b) in self.x.iter_mut().zip(row.chunks_exact(4)) {
            *x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
        rope_table(&self.inv_freq, self.pos, &mut self.cs);
        let n = self.pos + 1;
        let scale = 1.0 / math::sqrt(hd as f32);
        for (l, ly) in self.w.layers.iter().enumerate() {
            kernels::rmsnorm(&self.x, &ly.attn_norm, eps, &mut self.h);
            kernels::matvec_f32(ly.q, &self.h, &mut self.q, par);
            kernels::matvec_f32(ly.k, &self.h, &mut self.k, par);
            kernels::matvec_f32(ly.v, &self.h, &mut self.v, par);
            rope(&mut self.q, hd, &self.cs);
            rope(&mut self.k, hd, &self.cs);
            let kb = (l * 2) * self.max_ctx * kvd;
            let vb = (l * 2 + 1) * self.max_ctx * kvd;
            self.kv[kb + self.pos * kvd..kb + n * kvd].copy_from_slice(&self.k);
            self.kv[vb + self.pos * kvd..vb + n * kvd].copy_from_slice(&self.v);
            let s = &mut self.s[..n];
            for head in 0..n_head {
                let off = (head / rep) * hd;
                let qh = &self.q[head * hd..(head + 1) * hd];
                for (t, st) in s.iter_mut().enumerate() {
                    let kt = &self.kv[kb + t * kvd + off..kb + t * kvd + off + hd];
                    let mut dot = 0.0f32;
                    for j in 0..hd {
                        dot += qh[j] * kt[j];
                    }
                    *st = dot * scale;
                }
                let m = s
                    .iter()
                    .fold(f32::NEG_INFINITY, |m, &v| if v > m { v } else { m });
                let sum = kernels::exp_sub_sum(s, m);
                let oh = &mut self.o[head * hd..(head + 1) * hd];
                oh.fill(0.0);
                for (t, &e) in s.iter().enumerate() {
                    let w = e / sum;
                    let vt = &self.kv[vb + t * kvd + off..vb + t * kvd + off + hd];
                    for j in 0..hd {
                        oh[j] += w * vt[j];
                    }
                }
            }
            kernels::matvec_f32(ly.o, &self.o, &mut self.tmp, par);
            for i in 0..d {
                self.x[i] += self.tmp[i];
            }
            kernels::rmsnorm(&self.x, &ly.ffn_norm, eps, &mut self.h);
            kernels::matvec_f32(ly.gate, &self.h, &mut self.g, par);
            kernels::matvec_f32(ly.up, &self.h, &mut self.u, par);
            kernels::swiglu(&self.g, &self.u, &mut self.a);
            kernels::matvec_f32(ly.down, &self.a, &mut self.tmp, par);
            for i in 0..d {
                self.x[i] += self.tmp[i];
            }
        }
        kernels::rmsnorm(&self.x, &self.w.output_norm, eps, &mut self.h);
        kernels::matvec_f32(self.w.embd, &self.h, &mut self.logits, par);
        self.pos += 1;
        &self.logits
    }
}
