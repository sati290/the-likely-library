//! The arithmetic coder (ENGINE.md, *Coder*; why: DESIGN.md, *Coder*): logits → integer frequency
//! tables, an exact interval in arbitrary-precision integers, and addresses in base32. Model-free:
//! the caller steps the forward pass and hands each step's logits to [`Freqs::quantize`].
//!
//! Decoding (address → tokens) and encoding (tokens → address) go through the same [`Interval`],
//! so a decoded document's shortest address decodes to it again.

use alloc::{string::String, vec, vec::Vec};
use core::fmt;

use num_bigint::BigUint;

use crate::{Fnv, math::dexp};

/// The most a frequency table adds up to: 2²⁴.
pub const FREQ_TOTAL: u32 = 1 << 24;

/// One step's frequency table: every token at least 1, the total at most [`FREQ_TOTAL`].
pub struct Freqs {
    freq: Vec<u32>,
    total: u64,
    /// `exp(l_i − max)`, kept to avoid an allocation per step.
    p: Vec<f64>,
}

impl Freqs {
    /// A table for `vocab` tokens (1 ≤ `vocab` < 2²⁴), all zero until [`Freqs::quantize`].
    pub fn new(vocab: usize) -> Self {
        assert!(
            vocab >= 1 && vocab < FREQ_TOTAL as usize,
            "vocabulary of {vocab}"
        );
        Freqs {
            freq: vec![0; vocab],
            total: 0,
            p: vec![0.0; vocab],
        }
    }

    /// Fills the table from one step's logits (one per token, in token-id order).
    pub fn quantize(&mut self, logits: &[f32]) {
        assert_eq!(
            logits.len(),
            self.freq.len(),
            "logits for another vocabulary"
        );
        let mut m = f64::NEG_INFINITY;
        for &l in logits {
            let l = l as f64;
            if l > m {
                m = l;
            }
        }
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

    pub fn total(&self) -> u64 {
        self.total
    }

    /// The cumulative frequency below `sym`.
    pub fn cum(&self, sym: u32) -> u64 {
        self.freq[..sym as usize].iter().map(|&f| f as u64).sum()
    }

    /// The token whose slot holds `t` (< the total), and its cumulative frequency.
    pub fn find(&self, t: u64) -> (u32, u64) {
        let mut c = 0;
        for (i, &f) in self.freq.iter().enumerate() {
            if t < c + f as u64 {
                return (i as u32, c);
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
pub struct Interval {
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
    /// `f`, in a table adding up to `total`. The last token takes the remainder.
    pub fn narrow(&mut self, cum: u64, f: u32, total: u64) {
        self.renorm();
        let r = &self.range / total;
        let rc = r.clone() * cum;
        self.low += &rc;
        self.range = if cum + f as u64 == total {
            &self.range - rc
        } else {
            r * f
        };
    }

    /// The slot (< `total`) that the point `a` falls in, which must be inside the interval.
    pub fn target(&mut self, a: &Address, total: u64) -> u64 {
        self.renorm();
        let r = &self.range / total;
        // (a − low) × 2^(k + n), over r × 2^n.
        let d = (&a.v << self.k) - (&self.low << a.n);
        let t = d / (r << a.n);
        // The remainder belongs to the last slot.
        u64::try_from(&t).map_or(total - 1, |t| t.min(total - 1))
    }

    /// The shortest address inside the interval: the dyadic `v / 2ⁿ` with the smallest `n`.
    pub fn shortest(&self) -> Address {
        let high = &self.low + &self.range;
        // The smallest multiple of 2^(k − n) at or above low, if it is below high. Once a grid
        // has a point inside, every finer one does too, so the smallest n is a binary search.
        let at = |n: u64| {
            let sh = self.k - n;
            let v = (&self.low + ((BigUint::from(1u32) << sh) - 1u32)) >> sh;
            ((&v << sh) < high).then_some(v)
        };
        let (mut lo, mut hi) = (0, self.k); // at(k) is low itself
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if at(mid).is_some() {
                hi = mid
            } else {
                lo = mid + 1
            }
        }
        Address {
            v: at(lo).expect("the interval is never empty"),
            n: lo,
        }
    }
}

/// Decodes an address into tokens, one step at a time.
pub struct Decoder {
    address: Address,
    interval: Interval,
    fp: Fnv,
}

impl Decoder {
    pub fn new(address: Address) -> Self {
        Decoder {
            address,
            interval: Interval::default(),
            fp: Fnv::default(),
        }
    }

    /// The next token, from this step's table; hashes the table into the fingerprint.
    pub fn step(&mut self, freqs: &Freqs) -> u32 {
        freqs.hash_into(&mut self.fp);
        let t = self.interval.target(&self.address, freqs.total());
        let (sym, cum) = freqs.find(t);
        self.interval
            .narrow(cum, freqs.freqs()[sym as usize], freqs.total());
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
}

/// Encodes tokens into an address, one step at a time.
#[derive(Default)]
pub struct Encoder {
    interval: Interval,
}

impl Encoder {
    /// Codes `sym` with this step's table.
    pub fn step(&mut self, freqs: &Freqs, sym: u32) {
        let f = freqs.freqs()[sym as usize];
        self.interval.narrow(freqs.cum(sym), f, freqs.total());
    }

    /// The shortest address of the tokens so far.
    pub fn address(&self) -> Address {
        self.interval.shortest()
    }
}

/// The address characters, 5 bits each.
const ALPHABET: &[u8; 32] = b"0123456789abcdefghijklmnopqrstuv";

/// An address: the binary fraction `0.<n bits of v>`, followed by implicit zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    v: BigUint,
    n: u64,
}

/// A character that is neither an address character nor a separator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadChar(pub char);

impl fmt::Display for BadChar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "\"{}\" is not an address character (use 0-9, a-v)",
            self.0
        )
    }
}

impl Address {
    /// Reads an address: `0-9a-v` in either case; whitespace and `- . : /` are skipped.
    pub fn parse(s: &str) -> Result<Address, BadChar> {
        let mut digits = Vec::with_capacity(s.len());
        for c in s.chars() {
            if c.is_whitespace() || "-.:/".contains(c) {
                continue;
            }
            let lc = c.to_ascii_lowercase() as u8;
            match ALPHABET.iter().position(|&a| c.is_ascii() && a == lc) {
                Some(d) => digits.push(d as u8),
                None => return Err(BadChar(c)),
            }
        }
        let n = 5 * digits.len() as u64;
        Ok(Address {
            v: BigUint::from_radix_be(&digits, 32).unwrap_or_default(),
            n,
        })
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
        let digits = (&self.v << pad).to_radix_be(32);
        let mut s = String::with_capacity(chars);
        // Leading zeros that `to_radix_be` leaves out (it writes a lone 0 for zero).
        let lead = chars.saturating_sub(digits.len());
        s.extend(core::iter::repeat_n('0', lead));
        for &d in digits.iter().skip(digits.len().saturating_sub(chars)) {
            s.push(ALPHABET[d as usize] as char);
        }
        f.write_str(s.trim_end_matches('0'))
    }
}
