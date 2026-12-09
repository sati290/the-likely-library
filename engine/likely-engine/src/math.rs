//! Our own scalar maths: only `+ − × ÷`, integer operations and bit manipulation, so every
//! platform gives the same bits (no libm, no FMA). `core` has no `sqrt` or `exp` anyway.
//!
//! - [`round_even`]: f32 rounding to the nearest integer, ties to even (|x| < 2²²).
//! - [`sqrt`]: correctly rounded f32 square root, through an integer square root.
//! - [`exp`]: the f32 kernels' `exp` (softmax, SiLU).
//! - [`dexp`], [`ln`], [`sin_cos`]: f64, for RoPE's angles; `dexp` is also the coder's (Phase 2).

// Constants are written with every digit their derivation gives; the compiler rounds them.
// Some match `poc/coder.js` digit for digit rather than `core`'s named constants.
#![allow(clippy::excessive_precision, clippy::approx_constant)]

/// Round to the nearest integer, ties to even, for |x| < 2²² (as WASM's `f32x4.nearest`).
#[inline(always)]
pub fn round_even(x: f32) -> f32 {
    const MAGIC: f32 = 12_582_912.0; // 1.5 × 2²³
    (x + MAGIC) - MAGIC
}

/// Correctly rounded square root of a positive finite f32 (0 for 0; NaN otherwise).
pub fn sqrt(x: f32) -> f32 {
    let b = x.to_bits();
    if x == 0.0 {
        return x;
    }
    if b >> 31 != 0 || b >= 0x7f80_0000 {
        return if x == f32::INFINITY { x } else { f32::NAN };
    }
    // x = m × 2^e, m an integer with its top bit at bit 23.
    let (mut m, mut e) = if b >> 23 == 0 {
        let m = b & 0x7f_ffff; // subnormal
        let s = m.leading_zeros() - 8;
        ((m << s) as u64, -149 - s as i32)
    } else {
        (
            ((b & 0x7f_ffff) | 0x80_0000) as u64,
            ((b >> 23) as i32) - 150,
        )
    };
    if e & 1 != 0 {
        m <<= 1;
        e -= 1;
    }
    // sqrt(m × 2^e) = sqrt(m × 2^26) × 2^((e − 26) / 2). m × 2^26 is in [2^49, 2^51), so its
    // integer root r has 25 or 26 bits: a 24-bit mantissa, a rounding bit and a sticky bit.
    let big = m << 26;
    let r = big.isqrt();
    let mut sticky = r * r != big;
    let mut x = (e - 26) / 2; // exact: e − 26 is even
    let (q, round) = if r >> 25 != 0 {
        sticky |= r & 1 != 0;
        x += 2;
        ((r >> 2) as u32, (r >> 1) & 1 != 0)
    } else {
        x += 1;
        ((r >> 1) as u32, r & 1 != 0)
    };
    let q = if round && (sticky || q & 1 == 1) {
        q + 1
    } else {
        q
    };
    // value = q × 2^x, q in [2^23, 2^24] (2^24 after a carry, which the addition below turns
    // into the next exponent).
    let exp = (x + 23 + 127) as u32;
    f32::from_bits((exp << 23) + (q - 0x80_0000))
}

const INV_LN2_F: f32 = core::f32::consts::LOG2_E;
const LN2_HI_F: f32 = 0.693_145_751_953_125; // 16 significant bits: k × LN2_HI_F is exact
const LN2_LO_F: f32 = 1.428_606_765_330_187e-6;

/// The f32 kernels' `exp`. 0 below −87, +∞ above 88; in between, `2^k × p(r)` with
/// `k = round_even(x / ln 2)`, `r = x − k·ln2` (Cody–Waite in two parts) and `p` Taylor to r⁷,
/// within 2 ulp. The SIMD version does the same operations lane by lane.
#[inline(always)]
pub fn exp(x: f32) -> f32 {
    if x < -87.0 {
        return 0.0;
    }
    if x > 88.0 {
        return f32::INFINITY;
    }
    let k = round_even(x * INV_LN2_F);
    let r = (x - k * LN2_HI_F) - k * LN2_LO_F;
    let p = poly(r);
    let scale = f32::from_bits(((k as i32 + 127) as u32) << 23);
    p * scale
}

#[inline(always)]
pub(crate) fn poly(r: f32) -> f32 {
    const C7: f32 = 1.0 / 5040.0;
    const C6: f32 = 1.0 / 720.0;
    const C5: f32 = 1.0 / 120.0;
    const C4: f32 = 1.0 / 24.0;
    const C3: f32 = 1.0 / 6.0;
    const C2: f32 = 0.5;
    1.0 + r * (1.0 + r * (C2 + r * (C3 + r * (C4 + r * (C5 + r * (C6 + r * C7))))))
}

/// Exported for the SIMD kernels, which must use the same constants.
#[cfg_attr(
    not(all(target_arch = "wasm32", target_feature = "simd128")),
    allow(dead_code)
)]
pub(crate) const EXP_CONSTS: (f32, f32, f32) = (INV_LN2_F, LN2_HI_F, LN2_LO_F);

// --- f64 ----------------------------------------------------------------------------------------

/// JS `Math.round`: nearest, ties toward +∞.
#[inline]
fn js_round(x: f64) -> f64 {
    let f = floor(x);
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// floor for |x| < 2⁵², by bits-free arithmetic.
#[inline]
fn floor(x: f64) -> f64 {
    const TWO52: f64 = 4_503_599_627_370_496.0;
    if x.abs() >= TWO52 {
        return x;
    }
    // Truncate toward zero via the magic constant, then fix up.
    let t = if x >= 0.0 {
        (x + TWO52) - TWO52
    } else {
        (x - TWO52) + TWO52
    }; // round to nearest
    if t > x { t - 1.0 } else { t }
}

const DLN2_HI: f64 = 0.693_147_180_369_123_8;
const DLN2_LO: f64 = 1.908_214_929_270_587_7e-10;
const DINV_LN2: f64 = 1.0 / 0.693_147_180_559_945_3;

/// The coder's `exp` for x ≤ 0 (docs/decisions/0007-coder-exp-and-frequencies.md): bit for bit `poc/coder.js`'s `dexp`.
pub fn dexp(x: f64) -> f64 {
    if x < -50.0 {
        return 0.0;
    }
    let k = js_round(x * DINV_LN2);
    let r = (x - k * DLN2_HI) - k * DLN2_LO;
    let mut p = 1.0 / factorial(13);
    let mut n = 12;
    loop {
        p = p * r + 1.0 / factorial(n);
        if n == 0 {
            break;
        }
        n -= 1;
    }
    // 2^k by exact halving or doubling (k ≥ −73 here).
    let mut s = 1.0;
    let mut i = k as i32;
    while i < 0 {
        s *= 0.5;
        i += 1;
    }
    while i > 0 {
        s *= 2.0;
        i -= 1;
    }
    p * s
}

fn factorial(n: u32) -> f64 {
    let mut f = 1.0f64;
    for i in 2..=n {
        f *= i as f64;
    }
    f
}

/// Natural logarithm of a positive normal f64, within a few ulp: x = m × 2^e with m in
/// [√½, √2), ln m = 2·atanh((m − 1)/(m + 1)) as a series to f²³.
pub fn ln(x: f64) -> f64 {
    let b = x.to_bits();
    let mut e = ((b >> 52) & 0x7ff) as i64 - 1023;
    let mut m = f64::from_bits((b & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > core::f64::consts::SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    let f = (m - 1.0) / (m + 1.0);
    let f2 = f * f;
    let mut s = 1.0 / 23.0;
    let mut n: i32 = 21;
    while n >= 1 {
        s = s * f2 + 1.0 / n as f64;
        n -= 2;
    }
    let lnm = 2.0 * f * s;
    let e = e as f64;
    e * DLN2_HI + (e * DLN2_LO + lnm)
}

/// (sin x, cos x) for 0 ≤ x ≤ 2¹⁹ (RoPE's angles, at most the position): Cody–Waite reduction
/// by π/2 in three parts (fdlibm's constants), then Taylor series on |r| ≤ π/4.
pub fn sin_cos(x: f64) -> (f64, f64) {
    const INV_PIO2: f64 = 6.366_197_723_675_813_4e-1;
    const PIO2_1: f64 = 1.570_796_326_734_125_6; // first 33 bits of π/2
    const PIO2_2: f64 = 6.077_100_506_303_966e-11; // next 33 bits
    const PIO2_3: f64 = 2.022_266_248_795_950_6e-21; // the rest
    let k = floor(x * INV_PIO2 + 0.5);
    let r = ((x - k * PIO2_1) - k * PIO2_2) - k * PIO2_3;
    let r2 = r * r;
    // sin r = r − r³/3! + … − r¹⁷/17!; cos r = 1 − r²/2! + … + r¹⁸/18!.
    let mut s = 1.0 / factorial(17);
    let mut c = -1.0 / factorial(18);
    let mut n: u32 = 17;
    let mut sign = -1.0; // of the 1/15! term in sin
    while n >= 3 {
        n -= 2;
        s = s * r2 + sign / factorial(n);
        c = c * r2 - sign / factorial(n + 1);
        sign = -sign;
    }
    let c = c * r2 + 1.0;
    let s = s * r;
    match (k as i64) & 3 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn round_even_ties() {
        assert_eq!(round_even(0.5), 0.0);
        assert_eq!(round_even(1.5), 2.0);
        assert_eq!(round_even(2.5), 2.0);
        assert_eq!(round_even(-0.5), -0.0);
        assert_eq!(round_even(-1.5), -2.0);
        assert_eq!(round_even(126.5), 126.0);
        assert_eq!(round_even(-127.49), -127.0);
    }

    #[test]
    fn sqrt_is_correctly_rounded() {
        // Against the hardware's (IEEE, correctly rounded) on a sweep of bit patterns.
        let mut b: u32 = 1;
        while b < 0x7f80_0000 {
            let x = f32::from_bits(b);
            assert_eq!(sqrt(x).to_bits(), x.sqrt().to_bits(), "{x:e}");
            b += 997;
        }
        for x in [
            1.0f32,
            2.0,
            4.0,
            0.25,
            9.999_999_7e-6,
            f32::MAX,
            f32::MIN_POSITIVE,
        ] {
            assert_eq!(sqrt(x).to_bits(), x.sqrt().to_bits(), "{x:e}");
        }
    }

    #[test]
    fn exp_within_2_ulp() {
        let mut x = -87.0f32;
        while x <= 88.0 {
            let want = (x as f64).exp();
            let got = exp(x) as f64;
            let d = ((want as f32).to_bits() as i64 - (got as f32).to_bits() as i64).abs();
            assert!(d <= 2, "exp({x}) = {got:e}, want {want:e} ({d} ulp)");
            x += 0.000_731;
        }
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(exp(-100.0), 0.0);
        assert_eq!(exp(100.0), f32::INFINITY);
    }

    #[test]
    fn f64_functions_are_accurate() {
        for i in 0..32 {
            let want = 100_000f64.powf(-(2 * i) as f64 / 64.0);
            let got = dexp(-(2 * i) as f64 / 64.0 * ln(100_000.0));
            assert!(((got - want) / want).abs() < 1e-14, "{i}: {got} vs {want}");
        }
        let mut x = 0.0;
        while x < 5000.0 {
            let (s, c) = sin_cos(x);
            assert!(
                (s - x.sin()).abs() < 1e-12 && (c - x.cos()).abs() < 1e-12,
                "{x}"
            );
            x += 0.37;
        }
        for x in [0.5f64, 1.0, 2.0, 10.0, 1e-3, 1e10] {
            assert!(
                (ln(x) - x.ln()).abs() <= 4.0 * f64::EPSILON * x.ln().abs().max(1.0),
                "{x}"
            );
        }
        assert_eq!(dexp(0.0), 1.0);
        assert_eq!(dexp(-51.0), 0.0);
    }

    /// Golden values for `dexp`, computed once by `poc/coder.js`'s `dexp`: a regression check of
    /// ours, not a promise to match the POC (docs/decisions/0006-exact-bigint-coder.md). Bit patterns (x, dexp(x)): edges,
    /// both sides of k's rounding boundaries (x = −(k − ½)·ln 2), and pseudo-random x in
    /// (−50, 0]. Made with Deno:
    ///
    /// ```js
    /// const { dexp } = await import("file:///…/poc/coder.js");
    /// const xs = [0, -0, -1e-300, -1e-9, -0.1, -0.5, -1, -2.5, -10, -20.000001, -33.3,
    ///   -49.999999, -50, -50.000001, -51, -700];
    /// for (const k of [1, 2, 17, 36, 71, 72]) {
    ///   const b = -(k - 0.5) * Math.LN2; xs.push(b, b + 1e-12, b - 1e-12); }
    /// let s = 12345;
    /// for (let i = 0; i < 10; i++) { s = (s * 1103515245 + 12345) % 2147483648;
    ///   xs.push(-50 * s / 2147483648); }
    /// const dv = new DataView(new ArrayBuffer(8));
    /// const hex = (v) => { dv.setFloat64(0, v);
    ///   return "0x" + dv.getBigUint64(0).toString(16).padStart(16, "0"); };
    /// for (const x of xs) console.log(`(${hex(x)}, ${hex(dexp(x))}),`);
    /// ```
    #[test]
    fn dexp_golden() {
        let golden: [(u64, u64); 44] = [
            (0x0000000000000000, 0x3ff0000000000000),
            (0x8000000000000000, 0x3ff0000000000000),
            (0x81a56e1fc2f8f359, 0x3ff0000000000000),
            (0xbe112e0be826d695, 0x3fefffffff768fa1),
            (0xbfb999999999999a, 0x3fecf46d99d52b3a),
            (0xbfe0000000000000, 0x3fe368b2fc6f960a),
            (0xbff0000000000000, 0x3fd78b56362cef38),
            (0xc004000000000000, 0x3fb50385c094f425),
            (0xc024000000000000, 0x3f07cd79b5647c9a),
            (0xc034000010c6f7a1, 0x3e21b4852ce8568d),
            (0xc040a66666666666, 0x3cef165bb9b59d94),
            (0xc048fffff79c8430, 0x3b6d257f3d7d1ddf),
            (0xc049000000000000, 0x3b6d257d547e083f),
            (0xc049000008637bd0, 0x0000000000000000),
            (0xc049800000000000, 0x0000000000000000),
            (0xc085e00000000000, 0x0000000000000000),
            (0xbfd62e42fefa39ef, 0x3fe6a09e667f3bcc),
            (0xbfd62e42fef9f391, 0x3fe6a09e667f54ae),
            (0xbfd62e42fefa804d, 0x3fe6a09e667f22ec),
            (0xbff0a2b23f3bab73, 0x3fd6a09e667f3bcd),
            (0xbff0a2b23f3b99db, 0x3fd6a09e667f54ae),
            (0xbff0a2b23f3bbd0b, 0x3fd6a09e667f22ec),
            (0xc026dfb516f20bbe, 0x3ee6a09e667f3bd4),
            (0xc026dfb516f2098b, 0x3ee6a09e667f54b6),
            (0xc026dfb516f20df1, 0x3ee6a09e667f22f3),
            (0xc0389b5252dd9845, 0x3db6a09e667f3bd5),
            (0xc0389b5252dd972c, 0x3db6a09e667f54ab),
            (0xc0389b5252dd995e, 0x3db6a09e667f22fe),
            (0xc0486ef5ccdfa3d1, 0x3b86a09e667f3be3),
            (0xc0486ef5ccdfa344, 0x3b86a09e667f54d0),
            (0xc0486ef5ccdfa45e, 0x3b86a09e667f22f6),
            (0xc048c7aed8db8cb9, 0x3b76a09e667f3bd8),
            (0xc048c7aed8db8c2c, 0x3b76a09e667f54c4),
            (0xc048c7aed8db8d46, 0x3b76a09e667f22ea),
            (0xc04060fc649c0000, 0x3cfabc015bc162b6),
            (0xc02e7b3f40000000, 0x3e90230d21c8afa9),
            (0xc03f9fc9e0000000, 0x3d14c364c717e9a9),
            (0xc048e5a390000000, 0x3b71e7eabbac1ef5),
            (0xc040fc8db0000000, 0x3cdfb7b8e9e0c756),
            (0xc040d3fd50000000, 0x3ce5c5acfc5e91ca),
            (0xc0214511c0000000, 0x3f274dae4b8ff424),
            (0xc046144d1c800000, 0x3bf398f9a3844c1f),
            (0xc041ae8d76000000, 0x3cbf94b0cf43c20e),
            (0xc044b0389e000000, 0x3c33c7c889bde284),
        ];
        for (x, want) in golden {
            let x = f64::from_bits(x);
            assert_eq!(dexp(x).to_bits(), want, "dexp({x:e})");
        }
    }
}
