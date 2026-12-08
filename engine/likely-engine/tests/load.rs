//! The streaming load (`Load`): bytes and SHA-256 whatever the chunks, and its errors
//! (docs/spec/validation.md#tests).

use likely_engine::{Error, Load, open};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");

/// `sha256sum testdata/tiny.gguf`.
const TINY_SHA256: &str = "bc15ff1db532f867f1874c0d0461c26108e90b9e07cfb7ddbaf3b2068d10b0b7";

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn chunks_give_the_same_bytes_and_hash() {
    // One write, then chunks that don't divide the file or SHA-256's 64-byte blocks.
    for chunk in [GGUF.len(), 1, 63, 65, 4096, 100_000] {
        let mut l = Load::new(GGUF.len()).unwrap();
        for c in GGUF.chunks(chunk) {
            l.write(c).unwrap();
        }
        assert_eq!(l.loaded(), GGUF.len());
        let done = l.finish().unwrap();
        assert_eq!(done.bytes, GGUF, "chunk {chunk}");
        assert_eq!(hex(&done.sha256), TINY_SHA256, "chunk {chunk}");
        open(&done.bytes).unwrap();
    }
}

#[test]
fn spare_and_filled() {
    let mut l = Load::new(GGUF.len()).unwrap();
    while !l.spare().is_empty() {
        let at = l.loaded();
        let s = l.spare();
        let n = s.len().min(777);
        s[..n].copy_from_slice(&GGUF[at..at + n]);
        l.filled(n);
    }
    assert_eq!(hex(&l.finish().unwrap().sha256), TINY_SHA256);
}

/// FIPS 180-2's two-block example.
#[test]
fn sha256_vector() {
    let text = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    let mut l = Load::new(text.len()).unwrap();
    l.write(text).unwrap();
    assert_eq!(
        hex(&l.finish().unwrap().sha256),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn errors() {
    assert_eq!(Load::new(usize::MAX).err(), Some(Error::Memory));
    let mut l = Load::new(4).unwrap();
    l.write(b"abc").unwrap();
    assert_eq!(l.write(b"de").err(), Some(Error::File), "past the length");
    assert_eq!(l.loaded(), 3, "nothing of a refused write");
    assert_eq!(l.finish().err(), Some(Error::File), "short");
    let mut l = Load::new(0).unwrap();
    assert!(l.spare().is_empty());
    let empty = l.finish().unwrap();
    assert_eq!(open(&empty.bytes).err(), Some(Error::File));
}
