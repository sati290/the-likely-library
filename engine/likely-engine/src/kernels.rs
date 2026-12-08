//! The kernels, in the operation order of docs/spec/engine.md#kernels-and-operation-order. Each SIMD kernel
//! (WASM SIMD128, `simd` below) does the same float operations lane by lane as its scalar
//! version in [`scalar`], so the two give the same bits; integer sums are exact in any order.

use crate::gguf::{Q8_0_BYTES, QK};
use crate::math;
use crate::par::{self, Parallel};

/// A vector quantized to Q8_0, kept unpacked: the values and each block's scale (the f16 scale,
/// as f32).
pub struct Q8Vec {
    pub q: alloc::vec::Vec<i8>,
    pub d: alloc::vec::Vec<f32>,
}

impl Q8Vec {
    pub fn new(n: usize) -> Self {
        assert!(n.is_multiple_of(QK));
        Q8Vec {
            q: alloc::vec![0; n],
            d: alloc::vec![0.0; n / QK],
        }
    }
}

/// ggml's `quantize_row_q8_0`, rounding ties to even, per block of 32:
/// `d = max|x| / 127`, `id = d ≠ 0 ? 1/d : 0`, `q = round(x × id)`, stored scale `f16(d)`.
pub fn quantize(x: &[f32], out: &mut Q8Vec) {
    for (b, xb) in x.chunks_exact(QK).enumerate() {
        let (d16, d) = block_scale(xb);
        let id = if d != 0.0 { 1.0 / d } else { 0.0 };
        for (j, &v) in xb.iter().enumerate() {
            out.q[b * QK + j] = math::round_even(v * id) as i8;
        }
        out.d[b] = crate::f16::to_f32(d16);
    }
}

/// Quantize one block into its 34-byte Q8_0 form (the KV cache's).
pub fn quantize_block(x: &[f32], out: &mut [u8]) {
    let (d16, d) = block_scale(x);
    let id = if d != 0.0 { 1.0 / d } else { 0.0 };
    out[..2].copy_from_slice(&d16.to_le_bytes());
    for (j, &v) in x.iter().enumerate() {
        out[2 + j] = math::round_even(v * id) as i8 as u8;
    }
}

#[inline]
fn block_scale(x: &[f32]) -> (u16, f32) {
    let mut amax = 0.0f32;
    for &v in x {
        let a = v.abs();
        if a > amax {
            amax = a;
        }
    }
    let d = amax / 127.0;
    (crate::f16::from_f32(d), d)
}

#[inline(always)]
pub fn scale_of(block: &[u8], f16: &[f32]) -> f32 {
    f16[u16::from_le_bytes([block[0], block[1]]) as usize]
}

/// One Q8_0 row (packed 34-byte blocks) · a quantized vector (`xq`, its block scales `xd`): per
/// block the exact integer sum, then `sum += sumi × (dw × dx)`, blocks in order, in f32.
#[inline]
pub fn dot_row(w: &[u8], xq: &[i8], xd: &[f32], f16: &[f32]) -> f32 {
    let mut sum = 0.0f32;
    for (b, &dx) in xd.iter().enumerate() {
        let blk = &w[b * Q8_0_BYTES..(b + 1) * Q8_0_BYTES];
        let qs = &blk[2..];
        let xb = &xq[b * QK..(b + 1) * QK];
        let mut sumi = 0i32;
        for j in 0..QK {
            sumi += qs[j] as i8 as i32 * xb[j] as i32;
        }
        sum += sumi as f32 * (scale_of(blk, f16) * dx);
    }
    sum
}

/// `out[r] = w[r] · x` for every row of a Q8_0 matrix (`out.len()` rows), rows split across
/// threads: [`matmul`] for one token.
pub fn matvec(w: &[u8], x: &Q8Vec, out: &mut [f32], f16: &[f32], par: &dyn Parallel) {
    matmul(w, out.len(), x, 1, out, f16, par);
}

/// Weight bytes in one tile of a batched [`matmul`]: rows every token of the batch goes through
/// while they're still in cache.
const TILE_BYTES: usize = 32 * 1024;

/// `out[t·rows + r] = w[r] · x_t` for the first `n` tokens of a batch, `w` a Q8_0 matrix of `rows`
/// rows and `x` the tokens' quantized rows one after another: a [`matvec`] per token, rows split
/// across threads, but a tile of rows at a time, every token through each tile, so the weights are
/// read once per batch. Each value is [`matvec_rows`]'s, so the bits don't depend on the batch
/// (docs/spec/editions.md#determinism-rules).
pub fn matmul(
    w: &[u8],
    rows: usize,
    x: &Q8Vec,
    n: usize,
    out: &mut [f32],
    f16: &[f32],
    par: &dyn Parallel,
) {
    let tile = if n == 1 {
        rows
    } else {
        (TILE_BYTES / (w.len() / rows)).max(4) / 4 * 4
    };
    matmul_tiled(w, rows, x, n, out, f16, par, tile);
}

/// [`matmul`] with tiles of `tile` rows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn matmul_tiled(
    w: &[u8],
    rows: usize,
    x: &Q8Vec,
    n: usize,
    out: &mut [f32],
    f16: &[f32],
    par: &dyn Parallel,
    tile: usize,
) {
    assert!(rows > 0 && w.len().is_multiple_of(rows) && n > 0 && tile > 0);
    let row_bytes = w.len() / rows;
    let nb = row_bytes / Q8_0_BYTES;
    assert!(x.d.len() >= n * nb && out.len() >= n * rows);
    let chunks = par.threads().min(rows.div_ceil(64)).max(1);
    let per = rows.div_ceil(chunks).next_multiple_of(4);
    // Job j: rows j·per.. of every token.
    let mut parts = par::columns(out, n, rows, per);
    par.for_each(&mut parts, n, &|j, outs| {
        let start = j * per;
        let end = start + outs[0].len();
        for r0 in (start..end).step_by(tile) {
            let r1 = (r0 + tile).min(end);
            let wt = &w[r0 * row_bytes..r1 * row_bytes];
            for (t, o) in outs.iter_mut().enumerate() {
                let q = &x.q[t * nb * QK..(t + 1) * nb * QK];
                let o = &mut o[r0 - start..r1 - start];
                matvec_rows(wt, q, &x.d[t * nb..(t + 1) * nb], o, f16);
            }
        }
    });
}

/// `out[r] = dot_row(row r)` for consecutive rows.
pub fn matvec_rows(w: &[u8], xq: &[i8], xd: &[f32], out: &mut [f32], f16: &[f32]) {
    let row_bytes = xd.len() * Q8_0_BYTES;
    assert!(w.len() >= out.len() * row_bytes && xq.len() >= xd.len() * QK && f16.len() == 1 << 16);
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    simd::matvec_rows(w, xq, xd, out, f16);
    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    scalar::matvec_rows(w, xq, xd, out, f16);
}

/// Attention's output for one head: `o = Σ_t w[t] × deq(v_t)`, t in order, in f32 (each `v_t` the
/// head's `o.len() / 32` packed blocks at position t).
pub fn weighted_sum_q8(o: &mut [f32], w: &[f32], v: &[u8], f16: &[f32]) {
    let bytes = o.len() / QK * Q8_0_BYTES;
    assert!(v.len() >= w.len() * bytes && f16.len() == 1 << 16);
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    if o.len() == 64 {
        return simd::weighted_sum_64(o, w, v, f16);
    }
    scalar::weighted_sum_q8(o, w, v, f16)
}

/// f32 matvec for the reference path: `out[r] = Σ_j w[r][j] × x[j]`, j in order.
pub fn matvec_f32(w: &[u8], x: &[f32], out: &mut [f32], par: &dyn Parallel) {
    let n = x.len();
    let rows = out.len();
    let chunks = par.threads().min(rows.div_ceil(64)).max(1);
    let per = rows.div_ceil(chunks);
    let mut parts = par::columns(out, 1, rows, per);
    par.for_each(&mut parts, 1, &|j, outs| {
        for (i, o) in outs[0].iter_mut().enumerate() {
            let r = j * per + i;
            let row = &w[r * n * 4..(r + 1) * n * 4];
            let mut sum = 0.0f32;
            for (k, b) in row.chunks_exact(4).enumerate() {
                sum += f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * x[k];
            }
            *o = sum;
        }
    });
}

/// ggml's RMSNorm: each square in f32, summed in f64 in index order; `mean = (Σ / n) as f32`,
/// `scale = 1 / sqrt(mean + eps)` in f32; `out = (x × scale) × weight`.
pub fn rmsnorm(x: &[f32], weight: &[f32], eps: f32, out: &mut [f32]) {
    let mut sum = 0.0f64;
    for &v in x {
        sum += (v * v) as f64;
    }
    let mean = (sum / x.len() as f64) as f32;
    let scale = 1.0 / math::sqrt(mean + eps);
    for i in 0..x.len() {
        out[i] = (x[i] * scale) * weight[i];
    }
}

/// `x_i = exp(x_i − m)` for every i, returning `Σ` in index order (softmax's numerator and sum).
pub fn exp_sub_sum(x: &mut [f32], m: f32) -> f32 {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    simd::exp_sub(x, m);
    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    scalar::exp_sub(x, m);
    let mut s = 0.0f32;
    for &v in x.iter() {
        s += v;
    }
    s
}

/// SiLU then gate: `a = (g / (1 + exp(−g))) × u`.
pub fn swiglu(g: &[f32], u: &[f32], out: &mut [f32]) {
    for i in 0..g.len() {
        let x = g[i];
        out[i] = (x / (1.0 + math::exp(-x))) * u[i];
    }
}

/// The scalar kernels: what runs natively and in the scalar WASM build, and what each SIMD kernel
/// must equal bit for bit (the tests compare them under a WASM runtime).
pub(crate) mod scalar {
    use super::*;

    pub fn matvec_rows(w: &[u8], xq: &[i8], xd: &[f32], out: &mut [f32], f16: &[f32]) {
        let row_bytes = xd.len() * Q8_0_BYTES;
        for (r, o) in out.iter_mut().enumerate() {
            *o = dot_row(&w[r * row_bytes..(r + 1) * row_bytes], xq, xd, f16);
        }
    }

    pub fn weighted_sum_q8(o: &mut [f32], w: &[f32], v: &[u8], f16: &[f32]) {
        let bytes = o.len() / QK * Q8_0_BYTES;
        o.fill(0.0);
        for (t, &wt) in w.iter().enumerate() {
            for (b, blk) in v[t * bytes..(t + 1) * bytes]
                .chunks_exact(Q8_0_BYTES)
                .enumerate()
            {
                let d = scale_of(blk, f16);
                for j in 0..QK {
                    o[b * QK + j] += wt * ((blk[2 + j] as i8 as f32) * d);
                }
            }
        }
    }

    pub fn exp_sub(x: &mut [f32], m: f32) {
        for v in x.iter_mut() {
            *v = math::exp(*v - m);
        }
    }
}

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod simd {
    use super::*;
    use core::arch::wasm32::*;

    /// The f16 → f32 table, as an array: indexing it with a `u16` needs no bounds check.
    type F16 = [f32; 1 << 16];

    /// One packed Q8_0 block: the f16 scale, then 32 values.
    type Block = [u8; Q8_0_BYTES];

    #[inline(always)]
    fn load(b: &[u8; 16]) -> v128 {
        bytemuck::cast(*b)
    }

    /// The block's scale. One 16-bit load (WASM is little-endian): `from_le_bytes` would be two.
    #[inline(always)]
    fn scale(blk: &Block, f16: &F16) -> f32 {
        f16[bytemuck::pod_read_unaligned::<u16>(&blk[..2]) as usize]
    }

    /// The block's values `16·h..16·h + 16`.
    #[inline(always)]
    fn half(blk: &Block, h: usize) -> v128 {
        let (q, _) = blk[2 + 16 * h..].split_first_chunk::<16>().unwrap();
        load(q)
    }

    /// The integer sums of one block (4 lanes to add up), against `x` widened to i16.
    #[inline(always)]
    fn block_sums(blk: &Block, x: &[v128; 4]) -> v128 {
        let (w0, w1) = (half(blk, 0), half(blk, 1));
        let p0 = i32x4_dot_i16x8(i16x8_extend_low_i8x16(w0), x[0]);
        let p1 = i32x4_dot_i16x8(i16x8_extend_high_i8x16(w0), x[1]);
        let p2 = i32x4_dot_i16x8(i16x8_extend_low_i8x16(w1), x[2]);
        let p3 = i32x4_dot_i16x8(i16x8_extend_high_i8x16(w1), x[3]);
        i32x4_add(i32x4_add(p0, p1), i32x4_add(p2, p3))
    }

    /// Longest vector the SIMD matvec takes (its i16 copy of x lives on the stack).
    const MAX_X: usize = 2048;

    /// Four rows at a time, one lane per row: per block, each row's exact integer sum, then
    /// `acc += f32(sumi) × (dw × dx)` lane-wise, the scalar kernel's operations.
    pub fn matvec_rows(w: &[u8], xq: &[i8], xd: &[f32], out: &mut [f32], f16: &[f32]) {
        let nb = xd.len();
        let rows = out.len();
        if nb * QK > MAX_X {
            return scalar::matvec_rows(w, xq, xd, out, f16);
        }
        let f16: &F16 = f16.try_into().unwrap();
        // x widened to i16 once, four vectors per block.
        let mut x16 = [[i16x8_splat(0); 4]; MAX_X / QK];
        let x16 = &mut x16[..nb];
        let (xb, _) = bytemuck::cast_slice::<i8, u8>(xq).as_chunks::<16>();
        for (b, x) in x16.iter_mut().enumerate() {
            let (x0, x1) = (load(&xb[2 * b]), load(&xb[2 * b + 1]));
            *x = [
                i16x8_extend_low_i8x16(x0),
                i16x8_extend_high_i8x16(x0),
                i16x8_extend_low_i8x16(x1),
                i16x8_extend_high_i8x16(x1),
            ];
        }
        let (x16, xd) = (&x16[..nb], &xd[..nb]);
        let (wb, _) = w.as_chunks::<Q8_0_BYTES>();
        let (o4, _) = out.as_chunks_mut::<4>();
        for (r4, o) in o4.iter_mut().enumerate() {
            // The four rows' blocks, each sliced to `nb` so the loop below needs no checks.
            let r = r4 * 4 * nb;
            let (b0, b1) = (&wb[r..r + nb], &wb[r + nb..r + 2 * nb]);
            let (b2, b3) = (&wb[r + 2 * nb..r + 3 * nb], &wb[r + 3 * nb..r + 4 * nb]);
            let mut acc = f32x4_splat(0.0);
            for b in 0..nb {
                let x = &x16[b];
                let s0 = block_sums(&b0[b], x);
                let s1 = block_sums(&b1[b], x);
                let s2 = block_sums(&b2[b], x);
                let s3 = block_sums(&b3[b], x);
                // Transpose-add: lane k = the sum of s_k's lanes.
                let t0 = i32x4_add(
                    i32x4_shuffle::<0, 4, 1, 5>(s0, s1),
                    i32x4_shuffle::<2, 6, 3, 7>(s0, s1),
                );
                let t1 = i32x4_add(
                    i32x4_shuffle::<0, 4, 1, 5>(s2, s3),
                    i32x4_shuffle::<2, 6, 3, 7>(s2, s3),
                );
                let sumi = i32x4_add(
                    i32x4_shuffle::<0, 1, 4, 5>(t0, t1),
                    i32x4_shuffle::<2, 3, 6, 7>(t0, t1),
                );
                let dw = f32x4(
                    scale(&b0[b], f16),
                    scale(&b1[b], f16),
                    scale(&b2[b], f16),
                    scale(&b3[b], f16),
                );
                let d = f32x4_mul(dw, f32x4_splat(xd[b]));
                acc = f32x4_add(acc, f32x4_mul(f32x4_convert_i32x4(sumi), d));
            }
            *o = bytemuck::cast(acc);
        }
        let done = rows / 4 * 4;
        if done < rows {
            let rb = nb * Q8_0_BYTES;
            scalar::matvec_rows(&w[done * rb..rows * rb], xq, xd, &mut out[done..], f16);
        }
    }

    /// `weighted_sum_q8` for 64-value heads, the 64 sums held in 16 vectors across positions.
    pub fn weighted_sum_64(o: &mut [f32], w: &[f32], v: &[u8], f16: &[f32]) {
        let f16: &F16 = f16.try_into().unwrap();
        let mut acc = [f32x4_splat(0.0); 16];
        let (vb, _) = v.as_chunks::<Q8_0_BYTES>();
        let (positions, _) = vb.as_chunks::<2>();
        for (&wt, p) in w.iter().zip(positions) {
            let wv = f32x4_splat(wt);
            for (blk, bp) in p.iter().enumerate() {
                let d = f32x4_splat(scale(bp, f16));
                for h in 0..2 {
                    let q = half(bp, h);
                    let lo = i16x8_extend_low_i8x16(q);
                    let hi = i16x8_extend_high_i8x16(q);
                    let parts = [
                        i32x4_extend_low_i16x8(lo),
                        i32x4_extend_high_i16x8(lo),
                        i32x4_extend_low_i16x8(hi),
                        i32x4_extend_high_i16x8(hi),
                    ];
                    for (k, part) in parts.into_iter().enumerate() {
                        let i = blk * 8 + h * 4 + k;
                        let val = f32x4_mul(f32x4_convert_i32x4(part), d);
                        acc[i] = f32x4_add(acc[i], f32x4_mul(wv, val));
                    }
                }
            }
        }
        let (o4, _) = o.as_chunks_mut::<4>();
        for (oc, a) in o4.iter_mut().zip(acc) {
            *oc = bytemuck::cast(a);
        }
    }

    /// `exp(x − m)` lane-wise, the scalar `math::exp`'s operations.
    pub fn exp_sub(x: &mut [f32], m: f32) {
        let (inv_ln2, hi, lo) = math::EXP_CONSTS;
        let mv = f32x4_splat(m);
        let magic = f32x4_splat(12_582_912.0);
        let c = [
            1.0 / 5040.0,
            1.0 / 720.0,
            1.0 / 120.0,
            1.0 / 24.0,
            1.0 / 6.0,
            0.5f32,
        ];
        let one = f32x4_splat(1.0);
        let (fours, rest) = x.as_chunks_mut::<4>();
        for xc in fours {
            let v = f32x4_sub(bytemuck::cast(*xc), mv);
            let small = f32x4_lt(v, f32x4_splat(-87.0));
            let big = f32x4_gt(v, f32x4_splat(88.0));
            let vc = f32x4_max(f32x4_min(v, f32x4_splat(88.0)), f32x4_splat(-87.0));
            let k = f32x4_sub(f32x4_add(f32x4_mul(vc, f32x4_splat(inv_ln2)), magic), magic);
            let r = f32x4_sub(
                f32x4_sub(vc, f32x4_mul(k, f32x4_splat(hi))),
                f32x4_mul(k, f32x4_splat(lo)),
            );
            let mut q = f32x4_splat(c[0]);
            for &cc in &c[1..] {
                q = f32x4_add(f32x4_splat(cc), f32x4_mul(r, q));
            }
            q = f32x4_add(one, f32x4_mul(r, q));
            q = f32x4_add(one, f32x4_mul(r, q));
            let ki = i32x4_trunc_sat_f32x4(k);
            let scale = i32x4_shl(i32x4_add(ki, i32x4_splat(127)), 23);
            let res = f32x4_mul(q, scale);
            let res = v128_bitselect(f32x4_splat(0.0), res, small);
            let res = v128_bitselect(f32x4_splat(f32::INFINITY), res, big);
            *xc = bytemuck::cast(res);
        }
        for v in rest {
            *v = math::exp(*v - m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::par::Serial;
    use alloc::vec;
    use alloc::vec::Vec;

    #[test]
    fn quantize_matches_ggml() {
        let mut x = [0.0f32; 32];
        x[0] = 127.0;
        x[1] = 0.5; // tie: to even (0)
        x[2] = 1.5; // tie: to even (2)
        x[3] = -2.5; // tie: to even (−2)
        x[4] = -127.0;
        let mut q = Q8Vec::new(32);
        quantize(&x, &mut q);
        assert_eq!(q.d[0], 1.0);
        assert_eq!(&q.q[..5], &[127, 0, 2, -2, -127]);
        quantize(&[0.0; 32], &mut q);
        assert_eq!(q.d[0], 0.0);
        assert!(q.q.iter().all(|&v| v == 0));
        let mut blk = [0u8; 34];
        quantize_block(&x, &mut blk);
        assert_eq!(&blk[..2], &crate::f16::from_f32(1.0).to_le_bytes());
        assert_eq!(blk[2 + 3] as i8, -2);
    }

    #[test]
    fn matvec_threads_agree() {
        let f16 = crate::f16::table();
        let (rows, n) = (300, 64);
        let mut rng = Rng(1);
        let mut w = vec![0u8; rows * 2 * 34];
        for blk in w.chunks_exact_mut(34) {
            quantize_block(&rng.vec(32, 1.0), blk);
        }
        let xs = rng.vec(n, 1.0);
        let mut x = Q8Vec::new(n);
        quantize(&xs, &mut x);
        let mut a = vec![0.0; rows];
        let mut b = vec![0.0; rows];
        matvec(&w, &x, &mut a, &f16, &Serial);
        matvec(&w, &x, &mut b, &f16, &Reversed(7));
        assert_eq!(a, b);
    }

    /// A batched matmul gives each token's matvec, bit for bit, at any tile and thread count.
    #[test]
    fn matmul_matches_matvec() {
        let f16 = crate::f16::table();
        let mut rng = Rng(3);
        for nb in [1, 3] {
            let rows = 37;
            let w = blocks(&mut rng, rows * nb);
            for n in [1, 2, 5] {
                let xs = rng.vec(n * nb * QK, 2.0);
                let mut x = Q8Vec::new(n * nb * QK);
                quantize(&xs, &mut x);
                let mut want = vec![0.0; n * rows];
                for t in 0..n {
                    let mut xt = Q8Vec::new(nb * QK);
                    quantize(&xs[t * nb * QK..(t + 1) * nb * QK], &mut xt);
                    matvec(&w, &xt, &mut want[t * rows..(t + 1) * rows], &f16, &Serial);
                }
                for tile in [1, 4, 8, 36, 64] {
                    for par in [&Serial as &dyn Parallel, &Reversed(3)] {
                        let mut got = vec![0.0; n * rows];
                        matmul_tiled(&w, rows, &x, n, &mut got, &f16, par, tile);
                        assert_eq!(
                            bits(&got),
                            bits(&want),
                            "{nb} blocks, {n} tokens, tile {tile}"
                        );
                    }
                }
            }
        }
    }

    /// `n` threads' worth of jobs, run in reverse order: the bits must not change.
    struct Reversed(usize);
    impl Parallel for Reversed {
        fn threads(&self) -> usize {
            self.0
        }
        fn for_each(
            &self,
            parts: &mut [&mut [f32]],
            per: usize,
            f: &(dyn Fn(usize, &mut [&mut [f32]]) + Sync),
        ) {
            for (j, p) in parts.chunks_mut(per).enumerate().rev() {
                f(j, p);
            }
        }
    }

    /// A seeded generator for the tests' inputs, uniform in [−0.5, 0.5).
    struct Rng(u32);
    impl Rng {
        fn f(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / (1 << 24) as f32 - 0.5
        }
        fn vec(&mut self, n: usize, scale: f32) -> Vec<f32> {
            (0..n).map(|_| self.f() * scale).collect()
        }
    }

    /// `n` packed Q8_0 blocks of random values, block 1 (if any) all zero.
    fn blocks(rng: &mut Rng, n: usize) -> Vec<u8> {
        let mut out = vec![0u8; n * Q8_0_BYTES];
        for (i, blk) in out.chunks_exact_mut(Q8_0_BYTES).enumerate() {
            let v = if i == 1 {
                vec![0.0; QK]
            } else {
                rng.vec(QK, 4.0)
            };
            quantize_block(&v, blk);
        }
        out
    }

    fn bits(x: &[f32]) -> Vec<u32> {
        x.iter().map(|v| v.to_bits()).collect()
    }

    // The SIMD kernels against `scalar`: natively both sides are scalar; under a WASM runtime
    // with simd128 (docs/spec/validation.md#tests) this compares the real thing.

    #[test]
    fn matvec_rows_matches_scalar() {
        let f16 = crate::f16::table();
        let mut rng = Rng(7);
        // 64 blocks is the SIMD kernel's longest x (2,048 values); 65 takes its fallback.
        for nb in [1, 2, 6, 64, 65] {
            let xs = rng.vec(nb * QK, 2.0);
            let mut x = Q8Vec::new(nb * QK);
            quantize(&xs, &mut x);
            // Row counts around the SIMD kernel's 4-row step.
            for rows in [1, 3, 4, 5, 8, 13] {
                let w = blocks(&mut rng, rows * nb);
                let (mut a, mut b) = (vec![0.0; rows], vec![0.0; rows]);
                matvec_rows(&w, &x.q, &x.d, &mut a, &f16);
                scalar::matvec_rows(&w, &x.q, &x.d, &mut b, &f16);
                assert_eq!(bits(&a), bits(&b), "{nb} blocks, {rows} rows");
            }
        }
    }

    #[test]
    fn weighted_sum_matches_scalar() {
        let f16 = crate::f16::table();
        let mut rng = Rng(11);
        // 64 values per head takes the SIMD kernel; the others the scalar one in either build.
        for hd in [32, 64, 128] {
            for n in [1, 2, 17, 300] {
                let v = blocks(&mut rng, n * hd / QK);
                let w: Vec<f32> = (0..n).map(|_| rng.f() + 0.5).collect();
                let (mut a, mut b) = (vec![1.0; hd], vec![2.0; hd]);
                weighted_sum_q8(&mut a, &w, &v, &f16);
                scalar::weighted_sum_q8(&mut b, &w, &v, &f16);
                assert_eq!(bits(&a), bits(&b), "head {hd}, {n} positions");
            }
        }
    }

    #[test]
    fn exp_sub_matches_scalar() {
        let mut rng = Rng(13);
        // Lengths around the 4-lane step; values across exp's range and past both clamps.
        let edges = [0.0, -87.0, -87.01, 88.0, 88.01, -1e30, 1e30, -0.0];
        for n in 0..=13 {
            for m in [0.0f32, 3.0, -40.0] {
                let mut x = rng.vec(n, 400.0);
                for (i, e) in edges.iter().enumerate().take(n) {
                    if i % 2 == 0 {
                        x[i] = e + m;
                    }
                }
                let mut y = x.clone();
                let s = exp_sub_sum(&mut x, m);
                scalar::exp_sub(&mut y, m);
                let t = y.iter().fold(0.0f32, |a, &v| a + v);
                assert_eq!(bits(&x), bits(&y), "n {n}, m {m}");
                assert_eq!(s.to_bits(), t.to_bits());
            }
        }
    }
}
