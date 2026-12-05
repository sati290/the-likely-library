//! The tokenizer on SmolLM2-135M's vocabulary against HF `tokenizers`: `tokenizer_vectors.txt`,
//! from `tools/tokenizer_vectors.py` (docs/ENGINE.md, *Tokenizer*). Needs the dev edition's Q8_0
//! GGUF, so the tests are ignored by default:
//! `cargo test --release -p likely-engine --test tokenizer -- --ignored`. The GGUF is
//! `$LIKELY_GGUF`, or `.cache/weights/SmolLM2-135M-Q8_0.gguf` in the repo.

use std::path::PathBuf;
use std::sync::OnceLock;

use likely_engine::gguf::Gguf;
use likely_engine::tokenizer::{NoToken, Tokenizer, pre_tokenize};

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
    /// Where the engine refuses the text, if it does (a byte no token has).
    refused: Option<usize>,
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
            assert_eq!(f.len(), 4, "{l:?}");
            Vector {
                text: String::from_utf8(hex(f[0])).unwrap(),
                pieces: nums(f[1], ' '),
                ids: nums(f[2], ' '),
                refused: (!f[3].is_empty()).then(|| f[3].parse().unwrap()),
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
    let vs = vectors();
    assert!(vs.len() >= 200);
    let mut ids = vec![];
    for v in &vs {
        let mut pieces = vec![];
        pre_tokenize(&v.text, |p| pieces.push(p.len()));
        assert_eq!(pieces, v.pieces, "pieces of {:?}", v.text);
        ids.clear();
        if let Some(at) = v.refused {
            assert_eq!(
                t.encode(&v.text, &mut ids),
                Err(NoToken { at }),
                "{:?}",
                v.text
            );
            assert!(ids.is_empty());
            continue;
        }
        t.encode(&v.text, &mut ids).unwrap();
        assert_eq!(ids, v.ids, "tokens of {:?}", v.text);
        assert_eq!(t.decode(&ids), v.text.as_bytes(), "bytes of {:?}", v.text);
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
    // Each ASCII character is one token, which decodes to it, except those with none.
    for b in 0..0x80u8 {
        let mut ids = vec![];
        let r = t.encode(std::str::from_utf8(&[b]).unwrap(), &mut ids);
        if missing.contains(&b) {
            assert_eq!(r, Err(NoToken { at: 0 }));
        } else {
            assert_eq!(ids.len(), 1);
            assert_eq!(t.token_bytes(ids[0]), [b]);
        }
    }
    // Planes 4 to 11 (lead bytes 0xf1, 0xf2) have no token; the error points at the character.
    let mut ids = vec![];
    let at = |at| Err(NoToken { at });
    assert_eq!(t.encode("ab\u{3ffff}\u{40000}", &mut ids), at(6));
    assert_eq!(t.encode("\u{bffff}", &mut ids), at(0));
    t.encode("\u{c0000}", &mut ids).unwrap();
}
