//! The tokenizer on SmolLM2-135M's vocabulary against HF `tokenizers`: `tokenizer_vectors.txt`,
//! from `tools/tokenizer_vectors.py` (docs/spec/validation.md#tokenizer-vectors). Needs the dev edition's Q8_0
//! GGUF, so the tests are ignored by default:
//! `cargo test --release -p likely-engine --features validation --test tokenizer -- --ignored`. The GGUF is
//! `$LIKELY_GGUF`, or `.cache/weights/SmolLM2-135M-Q8_0.gguf` in the repo.

use std::path::PathBuf;
use std::sync::OnceLock;

use likely_engine::gguf::Gguf;
use likely_engine::tokenizer::{Tokenizer, pre_tokenize};

/// The tokenizer, read once for all tests.
fn tokenizer() -> &'static Tokenizer {
    static T: OnceLock<Tokenizer> = OnceLock::new();
    T.get_or_init(|| {
        let path = std::env::var_os("LIKELY_GGUF")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../.cache/weights/SmolLM2-135M-Q8_0.gguf")
            });
        let buf = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Tokenizer::from_gguf(&Gguf::parse(&buf).unwrap()).unwrap()
    })
}

const VECTORS: &str = include_str!("tokenizer_vectors.txt");

struct Vector {
    text: String,
    pieces: Vec<usize>,
    /// HF's ids.
    ids: Vec<u32>,
}

fn nums<T: std::str::FromStr<Err: std::fmt::Debug>>(s: &str, sep: char) -> Vec<T> {
    s.split(sep)
        .filter(|x| !x.is_empty())
        .map(|x| x.parse().unwrap())
        .collect()
}

fn vectors() -> Vec<Vector> {
    let hex = |s: &str| -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    };
    VECTORS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 3, "{l:?}");
            Vector {
                text: String::from_utf8(hex(f[0])).unwrap(),
                pieces: nums(f[1], ' '),
                ids: nums(f[2], ' '),
            }
        })
        .collect()
}

/// The bytes no token has, from the vectors' header.
fn missing_bytes() -> Vec<u8> {
    let line = VECTORS
        .lines()
        .find_map(|l| l.strip_prefix("# Bytes no token has: "))
        .unwrap();
    line.split(' ')
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn matches_hf_tokenizers() {
    let t = tokenizer();
    assert_eq!(t.n_tokens(), 49_152);
    let missing = missing_bytes();
    let vs = vectors();
    assert!(vs.len() >= 200);
    let mut ids = vec![];
    for v in &vs {
        let mut pieces = vec![];
        pre_tokenize(&v.text, |p| pieces.push(p.len()));
        assert_eq!(pieces, v.pieces, "pieces of {:?}", v.text);
        ids.clear();
        t.encode(&v.text, &mut ids);
        assert_eq!(ids, v.ids, "tokens of {:?}", v.text);
        // The text's bytes, less those no token has.
        let kept: Vec<u8> = v.text.bytes().filter(|b| !missing.contains(b)).collect();
        assert_eq!(t.decode(&ids), kept, "bytes of {:?}", v.text);
    }
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn control_and_byte_tokens() {
    let t = tokenizer();
    assert_eq!(t.token_bytes(0), b"<|endoftext|>");
    assert_eq!(t.token_bytes(16), b"<empty_output>");
    let missing = missing_bytes();
    assert_eq!(missing.len(), 21);
    // Each ASCII character is one token, which decodes to it, except those with none: dropped.
    for b in 0..0x80u8 {
        let mut ids = vec![];
        let dropped = t.encode(std::str::from_utf8(&[b]).unwrap(), &mut ids);
        assert_eq!(dropped, missing.contains(&b));
        if missing.contains(&b) {
            assert!(ids.is_empty());
        } else {
            assert_eq!(ids.len(), 1);
            assert_eq!(t.token_bytes(ids[0]), [b]);
        }
    }
    // Planes 4 to 11 (lead bytes 0xf1, 0xf2): the lead byte has no token, the rest do.
    let decoded = |s: &str| {
        let mut ids = vec![];
        t.encode(s, &mut ids);
        t.decode(&ids)
    };
    assert_eq!(decoded("\u{40000}"), &"\u{40000}".as_bytes()[1..]);
    assert_eq!(decoded("\u{bffff}"), &"\u{bffff}".as_bytes()[1..]);
    assert_eq!(decoded("\u{c0000}"), "\u{c0000}".as_bytes());
}
