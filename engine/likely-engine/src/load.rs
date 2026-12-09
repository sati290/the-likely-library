//! [`Loader`]: the GGUF streamed into one buffer allocated up front, hashed with SHA-256 on the way
//! (docs/decisions/0036-load-caller-buffer.md).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use sha2::{Digest, Sha256};

use crate::Error;

/// A load in progress: a buffer of the file's length, filled from the front and hashed as it
/// fills. Write the next bytes into [`Loader::spare`], mark them with [`Loader::filled`], then
/// [`Loader::finish`].
pub struct Loader {
    buf: Vec<u8>,
    at: usize,
    sha: Sha256,
}

/// A GGUF file in memory: its bytes, which [`crate::open`] borrows to make a model, and their
/// SHA-256, to check against the edition's.
pub struct ModelFile {
    pub bytes: Vec<u8>,
    pub sha256: [u8; 32],
}

impl ModelFile {
    /// The hash as 64 lowercase hex digits, as `sha256sum` and the edition record write it.
    pub fn sha256_hex(&self) -> String {
        let mut s = String::with_capacity(64);
        for b in self.sha256 {
            let _ = write!(s, "{b:02x}");
        }
        s
    }
}

impl Loader {
    /// A load of a file of `buf.len()` bytes into `buf`, allocated once by the caller (zeroed by
    /// the allocator, which is free on fresh pages); its bytes are overwritten as the file comes.
    pub fn new(buf: Vec<u8>) -> Loader {
        Loader {
            buf,
            at: 0,
            sha: Sha256::new(),
        }
    }

    /// The part not loaded yet, to write the next bytes into; then [`Loader::filled`].
    pub fn spare(&mut self) -> &mut [u8] {
        &mut self.buf[self.at..]
    }

    /// The first `n` bytes of [`Loader::spare`] are written: hashes them and moves on. Panics if `n`
    /// is past the end.
    pub fn filled(&mut self, n: usize) {
        let end = self.at + n;
        self.sha.update(&self.buf[self.at..end]);
        self.at = end;
    }

    /// The bytes and their hash: `Error::File` if fewer came than the length.
    pub fn finish(self) -> Result<ModelFile, Error> {
        if self.at != self.buf.len() {
            return Err(Error::File);
        }
        Ok(ModelFile {
            bytes: self.buf,
            sha256: self.sha.finalize().into(),
        })
    }
}
