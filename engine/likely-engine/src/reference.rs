//! The f32 reference path (native only, F32 GGUF): the Q8_0 path's steps with no quantization
//! anywhere, plain f32 matvecs and an f32 KV cache. It proves the architecture (RoPE mode, GQA
//! mapping, norms) against llama.cpp before quantization enters.

use alloc::vec;
use alloc::vec::Vec;

use crate::gguf::{Error, GGML_TYPE_F32, Gguf};
use crate::kernels;
use crate::math;
use crate::model::{Config, f32s, rope, rope_table, tensor};
use crate::par::Parallel;

struct Layer<'a> {
    attn_norm: Vec<f32>,
    ffn_norm: Vec<f32>,
    q: &'a [u8],
    k: &'a [u8],
    v: &'a [u8],
    o: &'a [u8],
    gate: &'a [u8],
    up: &'a [u8],
    down: &'a [u8],
}

pub struct Reference<'a> {
    pub cfg: Config,
    max_ctx: usize,
    inv_freq: Vec<f64>,
    embd: &'a [u8],
    output_norm: Vec<f32>,
    layers: Vec<Layer<'a>>,
    /// `[layer][K|V][position][kv_dim]`.
    kv: Vec<f32>,
    pos: usize,
    logits: Vec<f32>,
}

impl<'a> Reference<'a> {
    pub fn new(g: &Gguf<'a>, max_ctx: usize) -> Result<Self, Error> {
        let cfg = Config::from_gguf(g)?;
        let (d, kvd, f) = (cfg.dim, cfg.kv_dim(), cfg.ffn);
        let m = |name: &str, cols, rows| tensor(g, name, GGML_TYPE_F32, cols, rows);
        let norm = |name: &str| tensor(g, name, GGML_TYPE_F32, d, 1).map(f32s);
        let mut layers = Vec::new();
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
        Ok(Reference {
            max_ctx,
            inv_freq: cfg.inv_freq(),
            embd: m("token_embd.weight", d, cfg.vocab)?,
            output_norm: norm("output_norm.weight")?,
            layers,
            kv: vec![0.0; cfg.n_layer * 2 * max_ctx * kvd],
            pos: 0,
            logits: vec![0.0; cfg.vocab],
            cfg,
        })
    }

    pub fn reset(&mut self) {
        self.pos = 0;
    }

    pub fn step(&mut self, token: u32, par: &dyn Parallel) -> &[f32] {
        assert!(self.pos < self.max_ctx, "KV cache full");
        let c = self.cfg.clone();
        let (d, kvd, hd) = (c.dim, c.kv_dim(), c.head_dim);
        let mut x = f32s(&self.embd[token as usize * d * 4..(token as usize + 1) * d * 4]);
        let mut h = vec![0.0; d];
        let mut q = vec![0.0; d];
        let mut k = vec![0.0; kvd];
        let mut v = vec![0.0; kvd];
        let mut o = vec![0.0; d];
        let mut tmp = vec![0.0; d];
        let mut g = vec![0.0; c.ffn];
        let mut u = vec![0.0; c.ffn];
        let mut a = vec![0.0; c.ffn];
        let mut cs = vec![(0.0, 0.0); hd / 2];
        rope_table(&self.inv_freq, self.pos, &mut cs);
        let n = self.pos + 1;
        let rep = c.n_head / c.n_kv_head;
        let scale = 1.0 / math::sqrt(hd as f32);
        for (l, ly) in self.layers.iter().enumerate() {
            kernels::rmsnorm(&x, &ly.attn_norm, c.eps, &mut h);
            kernels::matvec_f32(ly.q, &h, &mut q, par);
            kernels::matvec_f32(ly.k, &h, &mut k, par);
            kernels::matvec_f32(ly.v, &h, &mut v, par);
            rope(&mut q, hd, &cs);
            rope(&mut k, hd, &cs);
            let kb = (l * 2) * self.max_ctx * kvd;
            let vb = (l * 2 + 1) * self.max_ctx * kvd;
            self.kv[kb + self.pos * kvd..kb + n * kvd].copy_from_slice(&k);
            self.kv[vb + self.pos * kvd..vb + n * kvd].copy_from_slice(&v);
            let mut s = vec![0.0f32; n];
            for head in 0..c.n_head {
                let off = (head / rep) * hd;
                let qh = &q[head * hd..(head + 1) * hd];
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
                let sum = kernels::exp_sub_sum(&mut s, m);
                let oh = &mut o[head * hd..(head + 1) * hd];
                oh.fill(0.0);
                for (t, &e) in s.iter().enumerate() {
                    let w = e / sum;
                    let vt = &self.kv[vb + t * kvd + off..vb + t * kvd + off + hd];
                    for j in 0..hd {
                        oh[j] += w * vt[j];
                    }
                }
            }
            kernels::matvec_f32(ly.o, &o, &mut tmp, par);
            for i in 0..d {
                x[i] += tmp[i];
            }
            kernels::rmsnorm(&x, &ly.ffn_norm, c.eps, &mut h);
            kernels::matvec_f32(ly.gate, &h, &mut g, par);
            kernels::matvec_f32(ly.up, &h, &mut u, par);
            kernels::swiglu(&g, &u, &mut a);
            kernels::matvec_f32(ly.down, &a, &mut tmp, par);
            for i in 0..d {
                x[i] += tmp[i];
            }
        }
        kernels::rmsnorm(&x, &self.output_norm, c.eps, &mut h);
        kernels::matvec_f32(self.embd, &h, &mut self.logits, par);
        self.pos += 1;
        &self.logits
    }
}
