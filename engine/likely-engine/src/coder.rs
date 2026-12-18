//! The arithmetic coder (why: docs/decisions/0006-exact-bigint-coder.md, docs/decisions/0007-coder-exp-and-frequencies.md): logits → integer frequency
//! tables, an exact interval in arbitrary-precision integers, and addresses in base32. Model-free:
//! the caller steps the forward pass and hands each step's logits to [`Freqs::quantize`].
//!
//! Decoding (address → tokens) and encoding (tokens → address) go through the same interval,
//! so a decoded document's shortest address decodes to it again.

use alloc::vec::Vec;
use core::fmt::{self, Write};

use num_bigint::BigUint;

use crate::{Error, Fnv, math::dexp};

/// The most a frequency table adds up to: 2²⁴.
pub const FREQ_TOTAL: u32 = 1 << 24;

/// Index of the largest logit, the lowest index on ties.
pub fn argmax(x: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in x.iter().enumerate() {
        if v > x[best] {
            best = i;
        }
    }
    best
}

/// One step's frequency table: every token at least 1, the total at most [`FREQ_TOTAL`].
pub struct Freqs {
    freq: Vec<u32>,
    total: u64,
    /// `exp(l_i − max)`, kept to avoid an allocation per step.
    p: Vec<f64>,
}

impl Freqs {
    /// A table for `vocab` tokens (1 ≤ `vocab` < 2²⁴), all zero until [`Freqs::quantize`].
    #[cfg(feature = "validation")]
    pub fn new(vocab: usize) -> Self {
        Freqs::try_new(vocab).expect("memory for a frequency table")
    }

    /// [`Freqs::new`], or [`Error::Memory`] if the table can't be allocated: a decoder's or
    /// encoder's, made with its slot (docs/decisions/0052-only-find-slot-fallible.md).
    pub(crate) fn try_new(vocab: usize) -> Result<Self, Error> {
        assert!(
            vocab >= 1 && vocab < FREQ_TOTAL as usize,
            "vocabulary of {vocab}"
        );
        Ok(Freqs {
            freq: crate::zeros(vocab)?,
            total: 0,
            p: crate::zeros(vocab)?,
        })
    }

    /// Fills the table from one step's logits (one per token, in token-id order).
    pub fn quantize(&mut self, logits: &[f32]) {
        assert_eq!(
            logits.len(),
            self.freq.len(),
            "logits for another vocabulary"
        );
        let m = logits[argmax(logits)] as f64;
        let mut s = 0.0;
        for (p, &l) in self.p.iter_mut().zip(logits) {
            *p = dexp(l as f64 - m);
            s += *p;
        }
        let scale = (FREQ_TOTAL as usize - self.freq.len()) as f64 / s;
        let mut total = 0;
        for (f, &p) in self.freq.iter_mut().zip(&self.p) {
            // p × scale is in [0, 2²⁴]: truncation is the floor.
            *f = 1 + (p * scale) as u32;
            total += *f as u64;
        }
        self.total = total;
    }

    pub fn freqs(&self) -> &[u32] {
        &self.freq
    }

    /// The table's total; 0 until [`Freqs::quantize`] fills it.
    pub fn total(&self) -> u64 {
        self.total
    }

    fn check_filled(&self) {
        assert!(self.total > 0, "a frequency table used before quantize");
    }

    /// The cumulative frequency below `sym`.
    fn cum(&self, sym: u32) -> u64 {
        self.freq[..sym as usize].iter().map(|&f| f as u64).sum()
    }

    /// The token whose slot holds `t` (< the total), its cumulative frequency and its frequency.
    fn find(&self, t: u64) -> (u32, u64, u32) {
        let mut c = 0;
        for (i, &f) in self.freq.iter().enumerate() {
            if t < c + f as u64 {
                return (i as u32, c, f);
            }
            c += f as u64;
        }
        panic!("slot {t} past the total {c}");
    }

    /// Hashes the table into a coder fingerprint: each frequency as one 32-bit word.
    pub fn hash_into(&self, fp: &mut Fnv) {
        for &f in &self.freq {
            fp.word(f);
        }
    }
}

/// Renormalize while the range is below 2⁴⁰, i.e. has at most 40 bits.
const RENORM_BITS: u64 = 40;
/// Bits added per renormalization.
const RENORM_SHIFT: u64 = 32;

/// The interval `[low, low + range) / 2^k`, narrowed one token at a time.
#[derive(Clone, Debug)]
struct Interval {
    low: BigUint,
    range: BigUint,
    k: u64,
}

impl Default for Interval {
    fn default() -> Self {
        Interval {
            low: BigUint::ZERO,
            range: BigUint::from(1u32) << 64u32,
            k: 64,
        }
    }
}

impl Interval {
    fn renorm(&mut self) {
        while self.range.bits() <= RENORM_BITS {
            self.low <<= RENORM_SHIFT;
            self.range <<= RENORM_SHIFT;
            self.k += RENORM_SHIFT;
        }
    }

    /// Narrows to the sub-interval of the token with cumulative frequency `cum` and frequency
    /// `f`, in a table adding up to `total`. The last token takes the remainder. Renormalizes
    /// afterwards, so the range always has more than 40 bits between steps.
    fn narrow(&mut self, cum: u64, f: u32, total: u64) {
        let r = &self.range / total;
        let rc = r.clone() * cum;
        self.low += &rc;
        self.range = if cum + f as u64 == total {
            &self.range - rc
        } else {
            r * f
        };
        self.renorm();
    }

    /// The slot (< `total`) that the point `a` falls in, which must be inside the interval.
    fn target(&self, a: &Address, total: u64) -> u64 {
        let r = &self.range / total;
        // floor((a − low) / r) with a = v / 2ⁿ and low over 2^k, in integers.
        let t = if self.k >= a.n {
            ((&a.v << (self.k - a.n)) - &self.low) / r
        } else {
            ((&a.v) - (&self.low << (a.n - self.k))) / (r << (a.n - self.k))
        };
        // The remainder belongs to the last slot.
        u64::try_from(&t).map_or(total - 1, |t| t.min(total - 1))
    }

    /// The shortest address inside the interval: the point `v / 2ⁿ` with the fewest bits.
    fn shortest(&self) -> Address {
        shortest(&self.low, &(&self.low + &self.range), self.k)
    }

    /// The fewest leading bits of `a` (inside the interval) that keep it inside whatever follows.
    fn used_bits(&self, a: &Address) -> u64 {
        used_bits(a, &self.low, &(&self.low + &self.range), self.k)
    }
}

/// The shortest address in `[low, high) / 2^k` (0 ≤ low < high ≤ 2^k): the bits `low − 1` and
/// `high − 1` share, then a 1. Those bits are where both bounds sit on the same side, and the 1
/// lands the point just above `low − 1`, so at or above `low`, and at most `high − 1`. With
/// `sh` bits dropped there is exactly one such point, so no shorter address fits.
fn shortest(low: &BigUint, high: &BigUint, k: u64) -> Address {
    if *low == BigUint::ZERO {
        return Address {
            v: BigUint::ZERO,
            n: 0,
        };
    }
    let below = low - 1u32;
    let top = high - 1u32;
    let sh = (&below ^ &top).bits() - 1;
    Address {
        v: top >> sh,
        n: k - sh,
    }
}

/// The fewest leading bits `j` of `a` (in `[low, high) / 2^k`) whose every continuation stays
/// inside: the cell `[⌊a·2ʲ⌋, ⌊a·2ʲ⌋ + 1) / 2ʲ` within the interval. On a common scale of `K`
/// bits, dropping the `K − j` bits below the cell keeps it at or above `low` while they reach no
/// higher than the top bit where `a` exceeds `low`, or than `low`'s trailing zeros; filling them
/// keeps it below `high` while they reach no higher than the top bit where `a` is below
/// `high − 1`, or than `high − 1`'s trailing ones (`high`'s trailing zeros). Cells nest, so every
/// longer prefix fits too.
fn used_bits(a: &Address, low: &BigUint, high: &BigUint, k: u64) -> u64 {
    let scale = k.max(a.n);
    let v = &a.v << (scale - a.n);
    let low = low << (scale - k);
    let high = high << (scale - k);
    // The most bits that can go below the cell: the top differing bit (none if equal, which the
    // trailing zeros then decide), or the trailing zeros.
    let free = |diff: BigUint, zeros: u64| diff.bits().saturating_sub(1).max(zeros);
    let above_low = low
        .trailing_zeros()
        .map_or(0, |z| scale - free(&v ^ &low, z));
    let below_high = scale
        - free(
            &v ^ (&high - 1u32),
            high.trailing_zeros().expect("high above zero"),
        );
    above_low.max(below_high)
}

/// Decodes an address into tokens, one step at a time.
pub struct IntervalDecoder {
    address: Address,
    interval: Interval,
    fp: Fnv,
}

impl IntervalDecoder {
    pub fn new(address: Address) -> Self {
        IntervalDecoder {
            address,
            interval: Interval::default(),
            fp: Fnv::default(),
        }
    }

    /// The next token, from this step's table; hashes the table into the fingerprint.
    pub fn step(&mut self, freqs: &Freqs) -> u32 {
        freqs.check_filled();
        freqs.hash_into(&mut self.fp);
        let t = self.interval.target(&self.address, freqs.total());
        let (sym, cum, f) = freqs.find(t);
        self.interval.narrow(cum, f, freqs.total());
        sym
    }

    /// The coder fingerprint: every table used so far.
    pub fn fingerprint(&self) -> Fnv {
        self.fp
    }

    /// Once the document has ended: its shortest address.
    pub fn shortest(&self) -> Address {
        self.interval.shortest()
    }

    /// Once the document has ended: the fewest leading characters of its address that every
    /// continuation of decodes to it; those characters alone are an address of it too.
    pub fn used(&self) -> u64 {
        self.interval.used_bits(&self.address).div_ceil(5)
    }
}

/// Encodes tokens into an address, one step at a time.
#[derive(Default)]
pub struct IntervalEncoder {
    interval: Interval,
}

impl IntervalEncoder {
    /// Codes `sym` with this step's table.
    pub fn step(&mut self, freqs: &Freqs, sym: u32) {
        freqs.check_filled();
        let f = freqs.freqs()[sym as usize];
        self.interval.narrow(freqs.cum(sym), f, freqs.total());
    }

    /// The shortest address of the tokens so far.
    pub fn address(&self) -> Address {
        self.interval.shortest()
    }
}

/// An address: the binary fraction `0.<n bits of v>`, followed by implicit zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    v: BigUint,
    n: u64,
}

impl Address {
    /// Reads an address: `0-9a-v` in either case; whitespace and `- . : /` are skipped.
    /// [`Error::Address`] with the first other character.
    pub fn parse(s: &str) -> Result<Address, Error> {
        let mut digits = Vec::with_capacity(s.len());
        for c in s.chars() {
            if c.is_whitespace() || "-.:/".contains(c) {
                continue;
            }
            digits.push(c.to_digit(32).ok_or(Error::Address(c))? as u8);
        }
        let n = 5 * digits.len() as u64;
        // `from_radix_be` reads no digits as None, not zero.
        let v = if digits.is_empty() {
            BigUint::ZERO
        } else {
            BigUint::from_radix_be(&digits, 32).expect("digits below 32")
        };
        Ok(Address { v, n })
    }

    /// An address from raw bits, most significant first (e.g. 256 random bytes for a random
    /// document).
    pub fn from_bytes(bytes: &[u8]) -> Address {
        Address {
            v: BigUint::from_bytes_be(bytes),
            n: 8 * bytes.len() as u64,
        }
    }

    /// Its bit count, `n`, with trailing zeros included.
    pub fn bits(&self) -> u64 {
        self.n
    }
}

/// Writes the address in base32, its trailing zero characters dropped (they change nothing).
impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let pad = (5 - self.n % 5) % 5;
        let chars = ((self.n + pad) / 5) as usize;
        // Least significant first, padded with the leading zeros `to_radix_le` leaves out (a
        // lone 0 for zero becomes none or several); v < 2ⁿ, so there are at most `chars` digits.
        let mut digits = (&self.v << pad).to_radix_le(32);
        digits.resize(chars, 0);
        // The trailing zero characters change nothing: dropped.
        let start = digits.iter().position(|&d| d != 0).unwrap_or(chars);
        digits[start..]
            .iter()
            .rev()
            .try_for_each(|&d| f.write_char(char::from_digit(d as u32, 32).unwrap()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The direct formula against trying every length in turn (as `poc/coder.js` does), on
    /// every interval of a small `k`.
    #[test]
    fn shortest_is_the_fewest_bits() {
        let k = 7u64;
        for low in 0u32..1 << k {
            for high in low + 1..=1 << k {
                let (l, h) = (BigUint::from(low), BigUint::from(high));
                let want = (0..=k)
                    .find_map(|n| {
                        let sh = k - n;
                        let v = (low + (1 << sh) - 1) >> sh;
                        ((v << sh) < high).then(|| Address { v: v.into(), n })
                    })
                    .unwrap();
                assert_eq!(shortest(&l, &h, k), want, "[{low}, {high})");
            }
        }
    }

    /// The closed form against trying every prefix in turn, for every point of every interval of
    /// a small `k`, with addresses shorter than, as long as and longer than `k` bits.
    #[test]
    fn used_bits_is_the_shortest_prefix_that_fits() {
        let k = 6u64;
        for n in [3u64, 6, 8] {
            for low in 0u32..1 << k {
                for high in low + 1..=1 << k {
                    let (l, h) = (BigUint::from(low), BigUint::from(high));
                    // a = v / 2ⁿ in [low, high) / 2^k.
                    for v in 0u32..1 << n {
                        let (vk, lk, hk) = if n >= k {
                            (v, low << (n - k), high << (n - k))
                        } else {
                            (v << (k - n), low, high)
                        };
                        if vk < lk || vk >= hk {
                            continue;
                        }
                        let scale = k.max(n);
                        let want = (0..=scale)
                            .find(|&j| {
                                let cell = (vk >> (scale - j)) << (scale - j);
                                cell >= lk && cell + (1 << (scale - j)) <= hk
                            })
                            .unwrap();
                        let a = Address { v: v.into(), n };
                        assert_eq!(
                            used_bits(&a, &l, &h, k),
                            want,
                            "{v}/2^{n} in [{low}, {high})/2^{k}"
                        );
                    }
                }
            }
        }
    }
}
