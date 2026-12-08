//! IEEE half precision ↔ f32, by bits (Rust's `f16` isn't stable). Round to nearest even. The
//! same bits as the `half` crate on every f32, NaN payloads aside (docs/decisions/0025-own-code-vs-crates.md).

/// f16 bits → f32. Exact (every f16 is an f32). `const`, so [`TABLE`] is built at compile time.
pub const fn to_f32(h: u16) -> f32 {
    let sign = ((h as u32) & 0x8000) << 16;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = if exp == 0x1f {
        sign | 0x7f80_0000 | (man << 13) // inf / NaN
    } else if exp != 0 {
        sign | ((exp + 112) << 23) | (man << 13)
    } else if man == 0 {
        sign
    } else {
        // Subnormal: normalise.
        let lz = man.leading_zeros() - 21; // shifts to bring the top bit to bit 10
        let man = (man << lz) & 0x3ff;
        sign | ((113 - lz) << 23) | (man << 13)
    };
    f32::from_bits(bits)
}

/// f32 → f16 bits, round to nearest, ties to even (overflow to inf, NaN kept quiet).
pub fn from_f32(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15; // biased f16 exponent
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        // Subnormal or zero in f16.
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000; // 24 bits
        let shift = (14 - e) as u32; // so that the result has 10 - (1 - e)... bits
        let q = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        let q = if rem > half || (rem == half && q & 1 == 1) {
            q + 1
        } else {
            q
        };
        return sign | q as u16;
    }
    let q = (man >> 13) as u16;
    let rem = man & 0x1fff;
    let mut h = sign | ((e as u16) << 10) | q;
    if rem > 0x1000 || (rem == 0x1000 && q & 1 == 1) {
        h += 1; // may carry into the exponent, up to inf: correct
    }
    h
}

/// f16 bits → f32 for every bit pattern, for the kernels' Q8_0 block scales: 256 KB, built at
/// compile time (docs/decisions/0038-f16-table-static.md). Indexed by a `u16`, it needs no bounds
/// check.
pub static TABLE: [f32; 1 << 16] = {
    let mut t = [0.0; 1 << 16];
    let mut h = 0;
    while h < t.len() {
        t[h] = to_f32(h as u16);
        h += 1;
    }
    t
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_to_f32() {
        for h in 0..=u16::MAX {
            assert_eq!(TABLE[h as usize].to_bits(), to_f32(h).to_bits(), "{h:#06x}");
        }
    }

    #[test]
    fn round_trips_every_f16() {
        for h in 0..=u16::MAX {
            let f = to_f32(h);
            if f.is_nan() {
                assert!(to_f32(from_f32(f)).is_nan());
            } else {
                assert_eq!(from_f32(f), h, "{h:#06x}");
            }
        }
    }

    #[test]
    fn known_values() {
        assert_eq!(to_f32(0x3c00), 1.0);
        assert_eq!(to_f32(0xc000), -2.0);
        assert_eq!(to_f32(0x0001), 5.960_464_5e-8);
        assert_eq!(to_f32(0x7bff), 65504.0);
        assert_eq!(from_f32(65520.0), 0x7c00); // rounds up to inf
        assert_eq!(from_f32(65519.99), 0x7bff);
        assert_eq!(from_f32(1.0 + 1.0 / 2048.0), 0x3c00); // tie to even (down)
        assert_eq!(from_f32(1.0 + 3.0 / 2048.0), 0x3c02); // tie to even (up)
        assert_eq!(from_f32(2.980_232_2e-8), 0x0000); // half the smallest subnormal: to even
        assert_eq!(from_f32(2.980_233e-8), 0x0001);
    }

    #[test]
    fn midpoints_round_to_even() {
        // Every midpoint between consecutive finite positive f16s.
        for h in 0u16..0x7bff {
            let (a, b) = (to_f32(h) as f64, to_f32(h + 1) as f64);
            let mid = ((a + b) / 2.0) as f32; // exact in f32
            let want = if h & 1 == 0 { h } else { h + 1 };
            assert_eq!(from_f32(mid), want, "{h:#06x}");
            assert_eq!(from_f32(f32::from_bits(mid.to_bits() + 1)), h + 1);
            assert_eq!(from_f32(f32::from_bits(mid.to_bits() - 1)), h);
        }
    }
}
