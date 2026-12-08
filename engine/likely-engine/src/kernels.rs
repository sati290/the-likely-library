//! The kernels, in the operation order of docs/spec/engine.md#kernels-and-operation-order. Each SIMD kernel
//! (WASM SIMD128, `simd` below) does the same float operations lane by lane as its scalar
//! version in [`scalar`], so the two give the same bits; integer sums are exact in any order.

use crate::gguf::{Q8_0_BYTES, QK};
use crate::math;
use crate::par::{Parallel, SyncPtr};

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

/// `out[r] = w[r] · x` for every row of a Q8_0 matrix (`out.len()` rows of `x.q.len()` values),
/// rows split across threads: [`matmul`] for one token.
pub fn matvec(w: &[u8], x: &Q8Vec, out: &mut [f32], f16: &[f32], par: &dyn Parallel) {
    matmul(w, &x.q, &x.d, out, out.len(), f16, par);
}

/// Weight bytes in one tile of a batched [`matmul`]: rows every token of the batch goes through
/// while they're still in cache.
const TILE_BYTES: usize = 32 * 1024;

/// `out[t·rows + r] = w[r] · x_t` for each token `t` of a batch, `x` the tokens' quantized rows one
/// after another (`xq`, their block scales `xd`): a [`matvec`] per token, rows split across threads,
/// but a tile of rows at a time, every token through each tile, so the weights are read once per
/// batch. Each value is [`matvec_rows`]'s, so the bits don't depend on the batch
/// (docs/spec/editions.md#determinism-rules).
pub fn matmul(
    w: &[u8],
    xq: &[i8],
    xd: &[f32],
    out: &mut [f32],
    rows: usize,
    f16: &[f32],
    par: &dyn Parallel,
) {
    assert!(rows > 0 && out.len() >= rows);
    let row_bytes = xd.len() / (out.len() / rows) * Q8_0_BYTES;
    let tile = (TILE_BYTES / row_bytes.max(1)).max(4) / 4 * 4;
    matmul_tiled(w, xq, xd, out, rows, f16, par, tile);
}

/// [`matmul`] with tiles of `tile` rows (one tile per thread's share for a single token).
#[allow(clippy::too_many_arguments)]
pub(crate) fn matmul_tiled(
    w: &[u8],
    xq: &[i8],
    xd: &[f32],
    out: &mut [f32],
    rows: usize,
    f16: &[f32],
    par: &dyn Parallel,
    tile: usize,
) {
    assert!(rows > 0 && out.len().is_multiple_of(rows) && tile > 0);
    let n = out.len() / rows;
    assert!(n > 0 && xd.len().is_multiple_of(n));
    let nb = xd.len() / n;
    let row_bytes = nb * Q8_0_BYTES;
    assert!(w.len() >= rows * row_bytes && xq.len() >= n * nb * QK);
    let tile = if n == 1 { rows } else { tile };
    let chunks = par.threads().min(rows.div_ceil(64)).max(1);
    let per = rows.div_ceil(chunks).next_multiple_of(4);
    let out_ptr = SyncPtr(out.as_mut_ptr());
    par.for_each(chunks, &|c| {
        let (start, end) = ((c * per).min(rows), ((c + 1) * per).min(rows));
        let mut r0 = start;
        while r0 < end {
            let r1 = (r0 + tile).min(end);
            let wt = &w[r0 * row_bytes..r1 * row_bytes];
            for t in 0..n {
                // Safety: each chunk writes only its own rows, of every token.
                let o = unsafe {
                    core::slice::from_raw_parts_mut(out_ptr.get().add(t * rows + r0), r1 - r0)
                };
                let (q, d) = (
                    &xq[t * nb * QK..(t + 1) * nb * QK],
                    &xd[t * nb..(t + 1) * nb],
                );
                matvec_rows(wt, q, d, o, f16);
            }
            r0 = r1;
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
    let out_ptr = SyncPtr(out.as_mut_ptr());
    par.for_each(chunks, &|c| {
        let start = (c * per).min(rows);
        let end = ((c + 1) * per).min(rows);
        for r in start..end {
            let row = &w[r * n * 4..(r + 1) * n * 4];
            let mut sum = 0.0f32;
            for (j, b) in row.chunks_exact(4).enumerate() {
                sum += f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * x[j];
            }
            // Safety: each chunk writes only its own rows.
            unsafe { *out_ptr.get().add(r) = sum };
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

    #[inline(always)]
    unsafe fn scale(p: *const u8, f16: *const f32) -> f32 {
        unsafe { *f16.add((p as *const u16).read_unaligned() as usize) }
    }

    /// The integer sums of one 32-value block (4 lanes to add up), against `x` widened to i16.
    #[inline(always)]
    unsafe fn block_sums(qs: *const u8, x: &[v128; 4]) -> v128 {
        let (w0, w1) = unsafe {
            (
                v128_load(qs as *const v128),
                v128_load(qs.add(16) as *const v128),
            )
        };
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
        let rb = nb * Q8_0_BYTES;
        let rows = out.len();
        if nb * QK > MAX_X {
            return scalar::matvec_rows(w, xq, xd, out, f16);
        }
        // x widened to i16 once, four vectors per block.
        let mut x16 = [[i16x8_splat(0); 4]; MAX_X / QK];
        let mut r = 0;
        // Safety: the caller checked the slices' lengths; WASM loads need no alignment.
        unsafe {
            let (xp, fp) = (xq.as_ptr() as *const u8, f16.as_ptr());
            for (b, xb) in x16.iter_mut().enumerate().take(nb) {
                let x0 = v128_load(xp.add(b * QK) as *const v128);
                let x1 = v128_load(xp.add(b * QK + 16) as *const v128);
                *xb = [
                    i16x8_extend_low_i8x16(x0),
                    i16x8_extend_high_i8x16(x0),
                    i16x8_extend_low_i8x16(x1),
                    i16x8_extend_high_i8x16(x1),
                ];
            }
            while r + 4 <= rows {
                let p0 = w.as_ptr().add(r * rb);
                let (p1, p2, p3) = (p0.add(rb), p0.add(2 * rb), p0.add(3 * rb));
                let mut acc = f32x4_splat(0.0);
                for b in 0..nb {
                    let x = x16.get_unchecked(b);
                    let o = b * Q8_0_BYTES;
                    let s0 = block_sums(p0.add(o + 2), x);
                    let s1 = block_sums(p1.add(o + 2), x);
                    let s2 = block_sums(p2.add(o + 2), x);
                    let s3 = block_sums(p3.add(o + 2), x);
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
                        scale(p0.add(o), fp),
                        scale(p1.add(o), fp),
                        scale(p2.add(o), fp),
                        scale(p3.add(o), fp),
                    );
                    let d = f32x4_mul(dw, f32x4_splat(*xd.get_unchecked(b)));
                    acc = f32x4_add(acc, f32x4_mul(f32x4_convert_i32x4(sumi), d));
                }
                v128_store(out.as_mut_ptr().add(r) as *mut v128, acc);
                r += 4;
            }
        }
        if r < rows {
            scalar::matvec_rows(&w[r * rb..rows * rb], xq, xd, &mut out[r..], f16);
        }
    }

    /// `weighted_sum_q8` for 64-value heads, the 64 sums held in 16 vectors across positions.
    pub fn weighted_sum_64(o: &mut [f32], w: &[f32], v: &[u8], f16: &[f32]) {
        let mut acc = [f32x4_splat(0.0); 16];
        // Safety: the caller checked the slices' lengths.
        unsafe {
            let fp = f16.as_ptr();
            for (t, &wt) in w.iter().enumerate() {
                let p = v.as_ptr().add(t * 2 * Q8_0_BYTES);
                let wv = f32x4_splat(wt);
                for blk in 0..2 {
                    let bp = p.add(blk * Q8_0_BYTES);
                    let d = f32x4_splat(scale(bp, fp));
                    for h in 0..2 {
                        let q = v128_load(bp.add(2 + 16 * h) as *const v128);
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
            for (i, a) in acc.iter().enumerate() {
                v128_store(o.as_mut_ptr().add(4 * i) as *mut v128, *a);
            }
        }
    }

    /// `exp(x − m)` lane-wise, the scalar `math::exp`'s operations.
    pub fn exp_sub(x: &mut [f32], m: f32) {
        let (inv_ln2, hi, lo) = math::EXP_CONSTS;
        let n4 = x.len() / 4 * 4;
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
        let mut i = 0;
        while i < n4 {
            let p = unsafe { x.as_mut_ptr().add(i) as *mut v128 };
            let v = f32x4_sub(unsafe { v128_load(p) }, mv);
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
            unsafe { v128_store(p, res) };
            i += 4;
        }
        for v in x[n4..].iter_mut() {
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
                        matmul_tiled(&w, &x.q, &x.d, &mut got, rows, &f16, par, tile);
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
        fn for_each(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
            for i in (0..n).rev() {
                f(i);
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
