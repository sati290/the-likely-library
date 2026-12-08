//! [`Load`]: the GGUF streamed into one buffer allocated up front, hashed with SHA-256 on the way
//! (docs/spec/model.md#gguf).

use alloc::vec::Vec;

use sha2::{Digest, Sha256};

use crate::Error;

/// A load in progress: a buffer of the file's length, filled from the front and hashed as it
/// fills. Write into [`Load::spare`] and mark it with [`Load::filled`], or copy with
/// [`Load::write`]; then [`Load::finish`].
pub struct Load {
    buf: Vec<u8>,
    at: usize,
    sha: Sha256,
}

/// A finished load: the file's bytes, for [`crate::open`], and their SHA-256.
pub struct Loaded {
    pub bytes: Vec<u8>,
    pub sha256: [u8; 32],
}

impl Load {
    /// Allocates the buffer for a file of `len` bytes, once: `Error::Memory` if it can't.
    pub fn new(len: usize) -> Result<Load, Error> {
        let mut buf = Vec::new();
        buf.try_reserve_exact(len).map_err(|_| Error::Memory)?;
        buf.resize(len, 0);
        Ok(Load {
            buf,
            at: 0,
            sha: Sha256::new(),
        })
    }

    /// Bytes loaded so far.
    pub fn loaded(&self) -> usize {
        self.at
    }

    /// The part not loaded yet, to write the next bytes into; then [`Load::filled`].
    pub fn spare(&mut self) -> &mut [u8] {
        &mut self.buf[self.at..]
    }

    /// The first `n` bytes of [`Load::spare`] are written: hashes them and moves on. Panics if `n`
    /// is past the end.
    pub fn filled(&mut self, n: usize) {
        let end = self.at + n;
        self.sha.update(&self.buf[self.at..end]);
        self.at = end;
    }

    /// Copies `bytes` in next: `Error::File` if they go past the file's length.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.spare()
            .get_mut(..bytes.len())
            .ok_or(Error::File)?
            .copy_from_slice(bytes);
        self.filled(bytes.len());
        Ok(())
    }

    /// The bytes and their hash: `Error::File` if fewer came than the length.
    pub fn finish(self) -> Result<Loaded, Error> {
        if self.at != self.buf.len() {
            return Err(Error::File);
        }
        Ok(Loaded {
            bytes: self.buf,
            sha256: self.sha.finalize().into(),
        })
    }
}
