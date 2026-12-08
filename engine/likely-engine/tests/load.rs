//! The streaming load (`Load`): bytes and SHA-256 whatever the chunks, and its errors
//! (docs/spec/validation.md#tests).

use likely_engine::{Error, Load, Loaded, open};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");

/// `sha256sum testdata/tiny.gguf`.
const TINY_SHA256: &str = "bc15ff1db532f867f1874c0d0461c26108e90b9e07cfb7ddbaf3b2068d10b0b7";

/// `bytes` loaded `chunk` bytes at a time.
fn load(bytes: &[u8], chunk: usize) -> Loaded {
    let mut l = Load::new(bytes.len()).unwrap();
    for c in bytes.chunks(chunk) {
        l.spare()[..c.len()].copy_from_slice(c);
        l.filled(c.len());
    }
    l.finish().unwrap()
}

#[test]
fn chunks_give_the_same_bytes_and_hash() {
    // One chunk, then chunks that don't divide the file or SHA-256's 64-byte blocks.
    for chunk in [GGUF.len(), 1, 63, 65, 4096, 100_000] {
        let done = load(GGUF, chunk);
        assert_eq!(done.bytes, GGUF, "chunk {chunk}");
        assert_eq!(done.sha256_hex(), TINY_SHA256, "chunk {chunk}");
        open(&done.bytes).unwrap();
    }
}

/// FIPS 180-2's two-block example.
#[test]
fn sha256_vector() {
    let text = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    assert_eq!(
        load(text, 7).sha256_hex(),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn errors() {
    assert_eq!(Load::new(usize::MAX).err(), Some(Error::Memory));
    let mut l = Load::new(4).unwrap();
    l.spare()[..3].copy_from_slice(b"abc");
    l.filled(3);
    assert_eq!(l.spare().len(), 1);
    assert_eq!(l.finish().err(), Some(Error::File), "short");
    let empty = load(b"", 1);
    assert_eq!(open(&empty.bytes).err(), Some(Error::File));
}
