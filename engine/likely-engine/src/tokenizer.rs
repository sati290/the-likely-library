//! The tokenizer: byte-level BPE (`gpt2` model, `smollm` pre-tokenizer) from the GGUF's metadata
//! (docs/decisions/0017-own-tokenizer.md). Only find tokenizes; decoding only turns token ids into bytes.

use alloc::collections::BinaryHeap;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Reverse;

use crate::gguf::{Error, Gguf};

mod unicode;
pub use unicode::UNICODE_VERSION;

/// A byte-level BPE vocabulary and its merges.
pub struct Tokenizer {
    /// Every token's bytes, concatenated: token `i` is `bytes[offsets[i]..offsets[i + 1]]`.
    bytes: Vec<u8>,
    offsets: Vec<u32>,
    /// The token for each single byte, if the vocabulary has one.
    byte_token: [Option<u32>; 256],
    /// The merges, sorted by pair: `(pair(left, right), rank, merged)`.
    merges: Vec<(u64, u32, u32)>,
}

fn pair(left: u32, right: u32) -> u64 {
    (left as u64) << 32 | right as u64
}

impl Tokenizer {
    /// Reads `tokenizer.ggml.tokens` and `tokenizer.ggml.merges`; refuses any tokenizer but `gpt2`
    /// with the `smollm` pre-tokenizer.
    pub fn from_gguf(g: &Gguf) -> Result<Self, Error> {
        if g.str("tokenizer.ggml.model")? != "gpt2" {
            return Err(Error::Wrong("tokenizer.ggml.model"));
        }
        if g.str("tokenizer.ggml.pre")? != "smollm" {
            return Err(Error::Wrong("tokenizer.ggml.pre"));
        }
        let t = Self::new(
            g.strings("tokenizer.ggml.tokens")?,
            g.strings("tokenizer.ggml.merges")?,
        )?;
        // Every id the model can produce must have bytes.
        if let Some(embd) = g.tensor("token_embd.weight")
            && embd.dims[1] != t.n_tokens() as u64
        {
            return Err(Error::Wrong("tokenizer.ggml.tokens"));
        }
        Ok(t)
    }

    /// From the vocabulary (GPT-2's byte-level text, in id order) and the merges (`"left right"`,
    /// by rank).
    fn new<'a>(
        tokens: impl Iterator<Item = &'a str>,
        merges: impl Iterator<Item = &'a str>,
    ) -> Result<Self, Error> {
        let wrong = Error::Wrong("tokenizer.ggml.tokens");
        let tokens: Vec<&str> = tokens.collect();
        if tokens.len() >= u32::MAX as usize {
            return Err(wrong);
        }

        let mut bytes = Vec::new();
        let mut offsets = Vec::with_capacity(tokens.len() + 1);
        offsets.push(0);
        for t in &tokens {
            for c in t.chars() {
                bytes.push(char_byte(c).ok_or(wrong.clone())?);
            }
            offsets.push(u32::try_from(bytes.len()).map_err(|_| wrong.clone())?);
        }

        let mut by_text: Vec<(&str, u32)> = tokens.iter().copied().zip(0..).collect();
        by_text.sort_unstable();
        let id = |text: &str| {
            by_text
                .binary_search_by(|(t, _)| (*t).cmp(text))
                .ok()
                .map(|i| by_text[i].1)
        };

        let mut buf = [0; 4];
        let byte_token = core::array::from_fn(|b| id(byte_char(b as u8).encode_utf8(&mut buf)));

        let mut text = String::new();
        let mut table = Vec::new();
        for (m, rank) in merges.zip(0u32..) {
            let wrong = Error::Wrong("tokenizer.ggml.merges");
            let (l, r) = m.split_once(' ').ok_or(wrong.clone())?;
            text.clear();
            text.push_str(l);
            text.push_str(r);
            let (Some(l), Some(r), Some(m)) = (id(l), id(r), id(&text)) else {
                return Err(wrong);
            };
            table.push((pair(l, r), rank, m));
        }
        table.sort_unstable();
        if table.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err(Error::Wrong("tokenizer.ggml.merges"));
        }

        Ok(Tokenizer {
            bytes,
            offsets,
            byte_token,
            merges: table,
        })
    }

    /// The number of tokens in the vocabulary.
    pub fn n_tokens(&self) -> usize {
        self.offsets.len() - 1
    }

    /// The bytes a token stands for (for a control token such as `<|endoftext|>`, its text).
    pub fn token_bytes(&self, id: u32) -> &[u8] {
        let i = id as usize;
        &self.bytes[self.offsets[i] as usize..self.offsets[i + 1] as usize]
    }

    /// The bytes of a run of tokens.
    pub fn decode(&self, ids: &[u32]) -> Vec<u8> {
        let mut out = Vec::new();
        for &id in ids {
            out.extend_from_slice(self.token_bytes(id));
        }
        out
    }

    /// The standard tokenization of `text`, appended to `out`. Special-token strings are plain
    /// text here. Bytes no token has are dropped, as HF `tokenizers` does (docs/decisions/0017-own-tokenizer.md);
    /// returns whether any were.
    pub fn encode(&self, text: &str, out: &mut Vec<u32>) -> bool {
        let mut dropped = false;
        pre_tokenize(text, |piece| dropped |= self.bpe(piece.as_bytes(), out));
        dropped
    }

    /// The merge for a pair of tokens: its rank and the merged token.
    fn merge(&self, left: u32, right: u32) -> Option<(u32, u32)> {
        let i = self
            .merges
            .binary_search_by_key(&pair(left, right), |m| m.0)
            .ok()?;
        Some((self.merges[i].1, self.merges[i].2))
    }

    /// One pre-tokenizer piece: its bytes as single-byte tokens (bytes no token has dropped, so
    /// their neighbours can merge, as in HF), then the lowest-ranked adjacent pair merged, the
    /// leftmost on ties, until no pair has a merge. Returns whether any byte was dropped.
    fn bpe(&self, word: &[u8], out: &mut Vec<u32>) -> bool {
        if let [b] = word {
            let t = self.byte_token[*b as usize];
            out.extend(t);
            return t.is_none();
        }
        let mut ids: Vec<u32> = word
            .iter()
            .filter_map(|&b| self.byte_token[b as usize])
            .collect();
        let n = ids.len();
        let dropped = n < word.len();
        if n < 2 {
            out.extend_from_slice(&ids);
            return dropped;
        }
        // Live symbols form a linked list over positions; `n` ends it, `usize::MAX` starts it
        // (in `prev`) or marks a merged-away symbol (in `next`).
        let mut next: Vec<usize> = (1..=n).collect();
        let mut prev: Vec<usize> = (0..n).map(|i| i.wrapping_sub(1)).collect();
        // Candidate merges as (rank, left position). A rank names one pair, so an entry is stale
        // when the pair now at its position has another rank (or none).
        let mut heap = BinaryHeap::new();
        let push = |heap: &mut BinaryHeap<_>, ids: &[u32], l: usize, r: usize| {
            if let Some((rank, _)) = self.merge(ids[l], ids[r]) {
                heap.push(Reverse((rank, l)));
            }
        };
        for i in 1..n {
            push(&mut heap, &ids, i - 1, i);
        }
        while let Some(Reverse((rank, l))) = heap.pop() {
            let r = next[l];
            if r >= n {
                continue;
            }
            let Some((k, m)) = self.merge(ids[l], ids[r]) else {
                continue;
            };
            if k != rank {
                continue;
            }
            ids[l] = m;
            next[l] = next[r];
            if next[r] < n {
                prev[next[r]] = l;
            }
            next[r] = usize::MAX;
            if prev[l] != usize::MAX {
                push(&mut heap, &ids, prev[l], l);
            }
            if next[l] < n {
                push(&mut heap, &ids, l, next[l]);
            }
        }
        let mut i = 0;
        while i < n {
            out.push(ids[i]);
            i = next[i];
        }
        dropped
    }
}

/// GPT-2's byte ↔ character map: printable bytes stand for themselves, the other 68 for
/// U+0100…U+0143 in byte order.
const fn printable(b: u8) -> bool {
    matches!(b, b'!'..=b'~' | 0xa1..=0xac | 0xae..=0xff)
}

/// The 68 bytes that aren't printable, in order: U+0100 + i stands for `UNPRINTABLE[i]`.
const UNPRINTABLE: [u8; 68] = {
    let mut t = [0; 68];
    let (mut b, mut n) = (0, 0);
    while b < 256 {
        if !printable(b as u8) {
            t[n] = b as u8;
            n += 1;
        }
        b += 1;
    }
    t
};

fn byte_char(b: u8) -> char {
    if printable(b) {
        return b as char;
    }
    let n = UNPRINTABLE.iter().position(|&x| x == b).unwrap() as u32;
    char::from_u32(0x100 + n).unwrap()
}

fn char_byte(c: char) -> Option<u8> {
    let c = c as u32;
    if c < 0x100 {
        return printable(c as u8).then_some(c as u8);
    }
    UNPRINTABLE.get((c - 0x100) as usize).copied()
}

/// A code point's class for the pre-tokenizer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Other,
    Letter,
    Number,
    Space,
}

fn class(c: char) -> Class {
    let c = c as u32;
    let i = unicode::RUNS.partition_point(|&r| r >> 2 <= c) - 1;
    match unicode::RUNS[i] & 3 {
        1 => Class::Letter,
        2 => Class::Number,
        3 => Class::Space,
        _ => Class::Other,
    }
}

/// The `smollm` pre-tokenizer, as llama.cpp and HF `tokenizers` do it: first every `\p{N}` is a
/// piece of its own, then each stretch between them is split by GPT-2's
/// `'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+`, written out by
/// hand (no regex crate does the lookahead). Calls `f` with each piece, in order; together they
/// are `text`.
pub fn pre_tokenize<'a>(text: &'a str, mut f: impl FnMut(&'a str)) {
    let cps: Vec<(usize, char, Class)> =
        text.char_indices().map(|(i, c)| (i, c, class(c))).collect();
    let at = |i: usize| cps.get(i).map_or(text.len(), |c| c.0);
    let mut start = 0;
    for i in 0..=cps.len() {
        let number = cps.get(i).is_some_and(|c| c.2 == Class::Number);
        if number || i == cps.len() {
            gpt2(&cps[start..i], &mut |a, b| {
                f(&text[at(start + a)..at(start + b)])
            });
            if number {
                f(&text[at(i)..at(i + 1)]);
            }
            start = i + 1;
        }
    }
}

/// GPT-2's split of one stretch (no numbers in it), as `[a, b)` ranges of code points. Follows
/// llama.cpp's `unicode_regex_split_custom_gpt2`.
fn gpt2(cps: &[(usize, char, Class)], f: &mut impl FnMut(usize, usize)) {
    let n = cps.len();
    let ch = |i: usize| cps.get(i).map(|c| c.1);
    let class = |i: usize| cps.get(i).map(|c| c.2);
    let mut pos = 0;
    while pos < n {
        let start = pos;
        let c = cps[pos].1;
        // 's|'t|'re|'ve|'m|'ll|'d
        if c == '\'' {
            let len = match (ch(pos + 1), ch(pos + 2)) {
                (Some('s' | 't' | 'm' | 'd'), _) => 2,
                (Some('r' | 'v'), Some('e')) | (Some('l'), Some('l')) => 3,
                _ => 0,
            };
            if len > 0 {
                pos += len;
                f(start, pos);
                continue;
            }
        }
        // ` ?\p{L}+`, ` ?\p{N}+`, ` ?[^\s\p{L}\p{N}]+`
        let space = c == ' ';
        let k = class(pos + space as usize);
        if k.is_some_and(|k| k != Class::Space) {
            pos += space as usize;
            while class(pos) == k {
                pos += 1;
            }
            f(start, pos);
            continue;
        }
        // `\s+(?!\S)`: a run of whitespace, less its last if a non-space follows; else `\s+`.
        let mut end = pos;
        while class(end) == Some(Class::Space) {
            end += 1;
        }
        pos = if end - pos > 1 && end < n {
            end - 1
        } else {
            end
        };
        f(start, pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn pieces(text: &str) -> Vec<&str> {
        let mut v = vec![];
        pre_tokenize(text, |p| v.push(p));
        v
    }

    /// The 256 byte tokens, then `extra`.
    fn tiny(extra: &[&str], merges: &[&str]) -> Tokenizer {
        let bytes: Vec<String> = (0..=255).map(|b| String::from(byte_char(b))).collect();
        let tokens = bytes
            .iter()
            .map(|s| s.as_str())
            .chain(extra.iter().copied());
        Tokenizer::new(tokens, merges.iter().copied()).unwrap()
    }

    fn encode(t: &Tokenizer, text: &str) -> Vec<u32> {
        let mut v = vec![];
        t.encode(text, &mut v);
        v
    }

    /// `encode` says whether bytes no token has were dropped: alone in a piece, or in a longer one.
    #[test]
    fn reports_dropped_bytes() {
        let bytes: Vec<String> = (0..=255)
            .filter(|&b| b != 1)
            .map(|b| String::from(byte_char(b)))
            .collect();
        let t = Tokenizer::new(bytes.iter().map(|s| s.as_str()), [].into_iter()).unwrap();
        let mut v = vec![];
        assert!(!t.encode("a b", &mut v));
        assert!(t.encode("\x01", &mut v));
        assert!(t.encode("a\x01\x01b", &mut v));
        assert_eq!(
            t.decode(&v),
            b"a b".iter().chain(b"ab").copied().collect::<Vec<_>>()
        );
    }

    #[test]
    fn bpe_merges_by_rank_then_leftmost() {
        // 256 "aa", 257 "ab", 258 "aab", 259 "Ġa"
        let t = tiny(&["aa", "ab", "aab", "Ġa"], &["a b", "a a", "aa b", "Ġ a"]);
        let a = b'a' as u32;
        assert_eq!(encode(&t, "ab"), [257]);
        assert_eq!(encode(&t, "aab"), [a, 257]); // "a b" outranks "a a"
        assert_eq!(encode(&t, "aaa"), [256, a]); // leftmost first
        assert_eq!(encode(&t, "aaaa"), [256, 256]);
        assert_eq!(encode(&t, " aab"), [259, 257]);
        assert_eq!(encode(&t, "a\u{0}é"), [a, 0, 0xc3, 0xa9]);
        assert_eq!(t.decode(&encode(&t, "x aab\té")), "x aab\té".as_bytes());
        assert_eq!(t.token_bytes(259), b" a");
        // A merge into a token that isn't there, and a token that isn't byte-level text.
        let bytes: Vec<String> = (0..=255).map(|b| String::from(byte_char(b))).collect();
        let tokens = || bytes.iter().map(|s| s.as_str());
        assert!(Tokenizer::new(tokens(), ["a b"].into_iter()).is_err());
        assert!(Tokenizer::new(tokens().chain(["\u{2000}"]), [].into_iter()).is_err());
        // No token for byte 0 (ids shift down by one; 255 is "!!"): dropped, and its neighbours in
        // a piece merge.
        let t = Tokenizer::new(tokens().skip(1).chain(["!!"]), ["! !"].into_iter()).unwrap();
        assert_eq!(encode(&t, "ab\u{0}"), [b'a' as u32 - 1, b'b' as u32 - 1]);
        assert_eq!(encode(&t, "!\u{0}!"), [255]);
        assert_eq!(encode(&t, "\u{0}"), []);
    }

    #[test]
    fn byte_map_is_gpt2s() {
        assert_eq!(byte_char(b'A'), 'A');
        assert_eq!(byte_char(b' '), 'Ġ');
        assert_eq!(byte_char(b'\n'), 'Ċ');
        assert_eq!(byte_char(0), '\u{100}');
        assert_eq!(byte_char(0xad), '\u{143}');
        for b in 0..=255 {
            assert_eq!(char_byte(byte_char(b)), Some(b));
        }
        assert_eq!(char_byte('\u{144}'), None);
        assert_eq!(char_byte('\u{ad}'), None);
    }

    #[test]
    fn classes() {
        assert_eq!(class('a'), Class::Letter);
        assert_eq!(class('é'), Class::Letter);
        assert_eq!(class('日'), Class::Letter);
        assert_eq!(class('7'), Class::Number);
        assert_eq!(class('½'), Class::Number);
        assert_eq!(class('٣'), Class::Number);
        assert_eq!(class(' '), Class::Space);
        assert_eq!(class('\n'), Class::Space);
        assert_eq!(class('\u{3000}'), Class::Space);
        assert_eq!(class('\u{1c}'), Class::Other);
        assert_eq!(class('!'), Class::Other);
        assert_eq!(class('\u{301}'), Class::Other); // a combining mark (Mn)
        assert_eq!(class('😀'), Class::Other);
        assert_eq!(class('\u{10ffff}'), Class::Other);
    }

    #[test]
    fn pre_tokenizer() {
        assert_eq!(pieces(""), Vec::<&str>::new());
        assert_eq!(pieces("Hello, world!"), ["Hello", ",", " world", "!"]);
        assert_eq!(pieces("a  b"), ["a", " ", " b"]);
        assert_eq!(pieces("a \n b"), ["a", " \n", " b"]);
        assert_eq!(pieces("a\nb"), ["a", "\n", "b"]);
        assert_eq!(pieces("a   "), ["a", "   "]);
        assert_eq!(pieces("x 12"), ["x", " ", "1", "2"]);
        assert_eq!(pieces("a  1"), ["a", "  ", "1"]);
        assert_eq!(pieces("it's 'll'"), ["it", "'s", " '", "ll", "'"]);
        assert_eq!(pieces("'re 'x"), ["'re", " '", "x"]);
        assert_eq!(pieces(" !? ..."), [" !?", " ..."]);
        assert_eq!(pieces("日本 語"), ["日本", " 語"]);
    }
}
