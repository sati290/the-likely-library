//! The streaming load (`Loader`): the same model and SHA-256 whatever the chunks, and its errors
//! (docs/architecture.md#validation).

use likely_engine::{Error, Loader, Model, Sha256, open};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");

/// `sha256sum testdata/tiny.gguf`.
const TINY_SHA256: &str = "bc15ff1db532f867f1874c0d0461c26108e90b9e07cfb7ddbaf3b2068d10b0b7";

/// A loader given `bytes` `chunk` bytes at a time.
fn fill(bytes: &[u8], chunk: usize) -> Loader {
    let mut l = Loader::new(vec![0; bytes.len()]);
    for c in bytes.chunks(chunk) {
        l.spare()[..c.len()].copy_from_slice(c);
        l.filled(c.len()).unwrap();
    }
    l
}

/// `bytes` loaded `chunk` bytes at a time, opened.
fn load(bytes: &[u8], chunk: usize) -> Box<dyn Model> {
    fill(bytes, chunk).finish().unwrap()
}

#[test]
fn chunks_give_the_same_bytes_and_hash() {
    // One chunk, then chunks that don't divide the file or SHA-256's 64-byte blocks.
    for chunk in [GGUF.len(), 1, 63, 65, 4096, 100_000] {
        let m = load(GGUF, chunk);
        assert_eq!(m.sha256().to_string(), TINY_SHA256, "chunk {chunk}");
        assert_eq!(m.file(), GGUF, "chunk {chunk}");
    }
    assert_eq!(
        open(GGUF.to_vec()).unwrap().sha256().to_string(),
        TINY_SHA256
    );
}

/// FIPS 180-2's two-block example, through the raw path (it isn't a GGUF).
#[test]
fn sha256_vector() {
    let text = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    let (bytes, sha) = fill(text, 7).finish_bytes().unwrap();
    assert_eq!(bytes, text);
    assert_eq!(
        sha.to_string(),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(Sha256([0xab; 32]).to_string(), "ab".repeat(32));
}

#[test]
fn errors() {
    let mut l = Loader::new(vec![0; 4]);
    l.spare()[..3].copy_from_slice(b"abc");
    l.filled(3).unwrap();
    assert_eq!(l.filled(2), Err(Error::File), "past the end");
    assert_eq!(l.spare().len(), 1, "nothing moved");
    assert_eq!(l.finish().err(), Some(Error::File), "short");
    assert_eq!(fill(b"", 1).finish().err(), Some(Error::File), "empty");
    assert_eq!(open(vec![]).err(), Some(Error::File));
}
