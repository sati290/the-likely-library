//! The tokenizer: byte-level BPE (`gpt2` model, `smollm` pre-tokenizer) from the GGUF's metadata
//! (ENGINE.md, *Tokenizer*). Only find tokenizes; decoding only turns token ids into bytes.

use alloc::collections::BinaryHeap;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Reverse;

use crate::gguf::{Error, Gguf, Value};

mod unicode;
pub use unicode::UNICODE_VERSION;

/// A byte-level BPE vocabulary and its merges.
pub struct Tokenizer {
    /// Every token's bytes, concatenated: token `i` is `bytes[ends[i - 1]..ends[i]]`.
    bytes: Vec<u8>,
    ends: Vec<u32>,
    /// The token for each single byte.
    byte_token: [u32; 256],
    /// The merges, sorted by pair: `(left << 32 | right, rank, merged)`.
    merges: Vec<(u64, u32, u32)>,
}

impl Tokenizer {
    /// Reads `tokenizer.ggml.tokens` and `tokenizer.ggml.merges`; refuses any tokenizer but `gpt2`
    /// with the `smollm` pre-tokenizer.
    pub fn from_gguf(g: &Gguf) -> Result<Self, Error> {
        let string = |key: &'static str| match g.get(key) {
            Some(Value::Str(s)) => Ok(*s),
            Some(_) => Err(Error::Wrong(key)),
            None => Err(Error::Missing(key)),
        };
        let strings = |key: &'static str| match g.get(key) {
            Some(Value::Array(a)) => a.strings().ok_or(Error::Wrong(key)),
            Some(_) => Err(Error::Wrong(key)),
            None => Err(Error::Missing(key)),
        };
        if string("tokenizer.ggml.model")? != "gpt2" {
            return Err(Error::Wrong("tokenizer.ggml.model"));
        }
        if string("tokenizer.ggml.pre")? != "smollm" {
            return Err(Error::Wrong("tokenizer.ggml.pre"));
        }
        Self::new(
            strings("tokenizer.ggml.tokens")?,
            strings("tokenizer.ggml.merges")?,
        )
    }

    /// From the vocabulary (GPT-2's byte-level text, in id order) and the merges (`"left right"`,
    /// by rank).
    fn new<'a>(
        tokens: impl Iterator<Item = &'a str>,
        merges_in: impl Iterator<Item = &'a str>,
    ) -> Result<Self, Error> {
        let tokens: Vec<&str> = tokens.collect();
        if tokens.len() >= u32::MAX as usize {
            return Err(Error::Wrong("tokenizer.ggml.tokens"));
        }

        let mut bytes = Vec::new();
        let mut ends = Vec::with_capacity(tokens.len());
        for t in &tokens {
            for c in t.chars() {
                bytes.push(char_byte(c).ok_or(Error::Wrong("tokenizer.ggml.tokens"))?);
            }
            ends.push(
                u32::try_from(bytes.len()).map_err(|_| Error::Wrong("tokenizer.ggml.tokens"))?,
            );
        }

        let mut by_text: Vec<(&str, u32)> = tokens.iter().zip(0..).map(|(&t, i)| (t, i)).collect();
        by_text.sort_unstable();
        let id = |text: &str| {
            by_text
                .binary_search_by(|(t, _)| (*t).cmp(text))
                .ok()
                .map(|i| by_text[i].1)
                .ok_or(Error::Wrong("tokenizer.ggml.tokens"))
        };

        let mut byte_token = [NONE; 256];
        let mut buf = [0; 4];
        for (b, t) in byte_token.iter_mut().enumerate() {
            *t = id(byte_char(b as u8).encode_utf8(&mut buf)).unwrap_or(NONE);
        }

        let mut text = String::new();
        let mut merges = Vec::new();
        for (m, rank) in merges_in.zip(0u32..) {
            let (l, r) = m
                .split_once(' ')
                .ok_or(Error::Wrong("tokenizer.ggml.merges"))?;
            text.clear();
            text.push_str(l);
            text.push_str(r);
            let key = (id(l)? as u64) << 32 | id(r)? as u64;
            merges.push((key, rank, id(&text)?));
        }
        merges.sort_unstable();
        if merges.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err(Error::Wrong("tokenizer.ggml.merges"));
        }

        Ok(Tokenizer {
            bytes,
            ends,
            byte_token,
            merges,
        })
    }

    /// The number of tokens.
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// The bytes a token stands for (for a control token such as `<|endoftext|>`, its text).
    pub fn token_bytes(&self, id: u32) -> &[u8] {
        let i = id as usize;
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        &self.bytes[start..self.ends[i] as usize]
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
    /// text here.
    ///
    /// A text holding a byte no token has (SmolLM2 lacks 21) isn't in the library: the error is
    /// the byte offset of the first character holding one, and `out` is unchanged. HF
    /// `tokenizers` and llama.cpp drop such bytes silently.
    pub fn encode(&self, text: &str, out: &mut Vec<u32>) -> Result<(), NoToken> {
        if let Some(at) = text
            .bytes()
            .position(|b| self.byte_token[b as usize] == NONE)
        {
            let at = (0..=at)
                .rev()
                .find(|&i| text.is_char_boundary(i))
                .unwrap_or(0);
            return Err(NoToken { at });
        }
        pre_tokenize(text, |piece| self.bpe(piece.as_bytes(), out));
        Ok(())
    }

    /// The merge for a pair of tokens: its rank and the merged token.
    fn merge(&self, left: u32, right: u32) -> Option<(u32, u32)> {
        let key = (left as u64) << 32 | right as u64;
        let i = self.merges.binary_search_by_key(&key, |m| m.0).ok()?;
        Some((self.merges[i].1, self.merges[i].2))
    }

    /// One pre-tokenizer piece: its bytes as single-byte tokens, then the lowest-ranked adjacent
    /// pair merged, the leftmost on ties, until no pair has a merge.
    fn bpe(&self, word: &[u8], out: &mut Vec<u32>) {
        let n = word.len();
        let mut ids: Vec<u32> = word.iter().map(|&b| self.byte_token[b as usize]).collect();
        // Live symbols form a linked list over positions; `n` ends it, `usize::MAX` starts it.
        let mut next: Vec<usize> = (1..=n).collect();
        let mut prev: Vec<usize> = (0..n).map(|i| i.wrapping_sub(1)).collect();
        // Candidate merges, (rank, left, right, left id, right id, merged); stale ones are skipped.
        let mut heap = BinaryHeap::new();
        let push = |heap: &mut BinaryHeap<_>, ids: &[u32], l: usize, r: usize| {
            if let Some((rank, m)) = self.merge(ids[l], ids[r]) {
                heap.push(Reverse((rank, l, r, ids[l], ids[r], m)));
            }
        };
        for i in 1..n {
            push(&mut heap, &ids, i - 1, i);
        }
        while let Some(Reverse((_, l, r, lid, rid, m))) = heap.pop() {
            if next[l] != r || ids[l] != lid || ids[r] != rid {
                continue;
            }
            ids[l] = m;
            next[l] = next[r];
            if next[r] < n {
                prev[next[r]] = l;
            }
            next[r] = usize::MAX; // dead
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
    }
}

/// No token for this byte.
const NONE: u32 = u32::MAX;

/// A text holding a byte no token has; `at` is the byte offset of the character holding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoToken {
    pub at: usize,
}

/// GPT-2's byte ↔ character map: printable bytes stand for themselves, the other 68 for
/// U+0100…U+0143 in byte order.
fn printable(b: u8) -> bool {
    matches!(b, b'!'..=b'~' | 0xa1..=0xac | 0xae..=0xff)
}

fn byte_char(b: u8) -> char {
    if printable(b) {
        return b as char;
    }
    let n = (0..b).filter(|&x| !printable(x)).count() as u32;
    char::from_u32(0x100 + n).unwrap()
}

fn char_byte(c: char) -> Option<u8> {
    let c = c as u32;
    if c < 0x100 {
        let b = c as u8;
        return printable(b).then_some(b);
    }
    (0..=255u8)
        .filter(|&b| !printable(b))
        .nth((c - 0x100) as usize)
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
    for (i, &(_, _, k)) in cps.iter().enumerate() {
        if k == Class::Number {
            gpt2(&cps[start..i], &mut |a, b| {
                f(&text[at(start + a)..at(start + b)])
            });
            f(&text[at(i)..at(i + 1)]);
            start = i + 1;
        }
    }
    gpt2(&cps[start..], &mut |a, b| {
        f(&text[at(start + a)..at(start + b)])
    });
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
                (Some('r'), Some('e')) | (Some('v'), Some('e')) | (Some('l'), Some('l')) => 3,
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
        t.encode(text, &mut v).unwrap();
        v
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
        let t = Tokenizer::new(tokens().skip(1), [].into_iter()).unwrap(); // no token for byte 0
        assert_eq!(t.encode("ab\u{0}", &mut vec![]), Err(NoToken { at: 2 }));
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
