//! The tokenizer on SmolLM2-135M's vocabulary against HF `tokenizers` (`tokenizer_vectors.txt`,
//! from `tools/tokenizer_vectors.py`). Needs the dev edition's Q8_0 GGUF, so the tests are ignored
//! by default: `cargo test -p likely-engine --test tokenizer -- --ignored`. The GGUF is
//! `$LIKELY_GGUF`, or `.cache/weights/SmolLM2-135M-Q8_0.gguf` in the repo
//! (`python tools/weights.py build SmolLM2-135M-Q8_0`).

use std::path::PathBuf;

use likely_engine::gguf::Gguf;
use likely_engine::tokenizer::{NoToken, Tokenizer, pre_tokenize};

fn gguf() -> Vec<u8> {
    let path = std::env::var_os("LIKELY_GGUF")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../.cache/weights/SmolLM2-135M-Q8_0.gguf")
        });
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

struct Vector {
    text: String,
    pieces: Vec<usize>,
    /// HF's ids, or `None` if the engine refuses the text (a byte no token has).
    ids: Option<Vec<u32>>,
}

fn vectors() -> Vec<Vector> {
    let hex = |s: &str| -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    };
    let nums = |s: &str| -> Vec<u32> {
        s.split(' ')
            .filter(|x| !x.is_empty())
            .map(|x| x.parse().unwrap())
            .collect()
    };
    include_str!("tokenizer_vectors.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 3, "{l:?}");
            Vector {
                text: String::from_utf8(hex(f[0])).unwrap(),
                pieces: nums(f[1]).into_iter().map(|n| n as usize).collect(),
                ids: (f[2] != "-").then(|| nums(f[2])),
            }
        })
        .collect()
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn matches_hf_tokenizers() {
    let buf = gguf();
    let t = Tokenizer::from_gguf(&Gguf::parse(&buf).unwrap()).unwrap();
    assert_eq!(t.len(), 49_152);
    let vs = vectors();
    assert!(vs.len() >= 200);
    let mut ids = vec![];
    for v in &vs {
        let mut pieces = vec![];
        pre_tokenize(&v.text, |p| pieces.push(p.len()));
        assert_eq!(pieces, v.pieces, "pieces of {:?}", v.text);
        ids.clear();
        let Some(want) = &v.ids else {
            assert!(t.encode(&v.text, &mut ids).is_err(), "{:?}", v.text);
            assert!(ids.is_empty());
            continue;
        };
        t.encode(&v.text, &mut ids).unwrap();
        assert_eq!(&ids, want, "tokens of {:?}", v.text);
        assert_eq!(t.decode(&ids), v.text.as_bytes(), "bytes of {:?}", v.text);
    }
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn control_and_byte_tokens() {
    let buf = gguf();
    let t = Tokenizer::from_gguf(&Gguf::parse(&buf).unwrap()).unwrap();
    assert_eq!(t.token_bytes(0), b"<|endoftext|>");
    assert_eq!(t.token_bytes(16), b"<empty_output>");
    // Each ASCII character is one token, which decodes to it, except the six with none.
    for b in 0..0x80u8 {
        let mut ids = vec![];
        let r = t.encode(std::str::from_utf8(&[b]).unwrap(), &mut ids);
        if [4, 6, 0x13, 0x14, 0x16, 0x1d].contains(&b) {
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
    let total: usize = (0..t.len() as u32).map(|i| t.token_bytes(i).len()).sum();
    assert!(total > 49_152);
}
