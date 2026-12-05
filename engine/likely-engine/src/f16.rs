//! IEEE half precision ↔ f32 by bits, through the `half` crate (round to nearest even), and the
//! kernels' lookup table. ENGINE.md, *Our own code, and why*: our own conversion gave the same bits
//! on every f32 (NaN payloads aside), so the crate replaced it.

/// f16 bits → f32. Exact (every f16 is an f32).
#[inline]
pub fn to_f32(h: u16) -> f32 {
    half::f16::from_bits(h).to_f32()
}

/// f32 → f16 bits, round to nearest, ties to even (overflow to inf).
#[inline]
pub fn from_f32(x: f32) -> u16 {
    half::f16::from_f32(x).to_bits()
}

/// All 65,536 conversions, for the kernels (256 KB).
pub fn table() -> alloc::vec::Vec<f32> {
    (0..=u16::MAX).map(to_f32).collect()
}

#[cfg(test)]
mod tests {
    //! Pins the crate's behaviour that the kernels and the KV cache rely on.
    use super::*;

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
