//! [`Loader`]: the GGUF streamed into one buffer allocated up front, hashed with SHA-256 on the way
//! (docs/decisions/0050-load-write-chunks.md), then opened as a model that owns the buffer
//! (docs/decisions/0040-model-owns-its-file.md).

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::fmt;

use sha2::Digest;

use crate::{Error, Model};

/// A load in progress: a buffer of the file's length, filled from the front and hashed as it
/// fills. Give it the file in order with [`Loader::write`], then [`Loader::finish`].
pub struct Loader {
    buf: Vec<u8>,
    at: usize,
    sha: sha2::Sha256,
}

/// A file's SHA-256, to check against the edition's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sha256(pub [u8; 32]);

/// The hash as 64 lowercase hex digits, as `sha256sum` and the edition record write it.
impl fmt::Display for Sha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl Loader {
    /// A load of a file of `buf.len()` bytes into `buf`, allocated once by the caller (zeroed by
    /// the allocator, which is free on fresh pages); its bytes are overwritten as the file comes.
    pub fn new(buf: Vec<u8>) -> Loader {
        Loader {
            buf,
            at: 0,
            sha: sha2::Sha256::new(),
        }
    }

    /// A load of a file already wholly in memory: hashes it, copying nothing.
    pub fn whole(buf: Vec<u8>) -> Loader {
        let sha = sha2::Sha256::new_with_prefix(&buf);
        Loader {
            at: buf.len(),
            buf,
            sha,
        }
    }

    /// Copies the file's next bytes in after the last ones and hashes them. [`Error::File`] if they
    /// go past the end, a file longer than its length: then nothing is written.
    pub fn write(&mut self, chunk: &[u8]) -> Result<(), Error> {
        let end = self.at + chunk.len();
        let Some(dst) = self.buf.get_mut(self.at..end) else {
            return Err(Error::File);
        };
        dst.copy_from_slice(chunk);
        self.sha.update(chunk);
        self.at = end;
        Ok(())
    }

    /// Bytes still to come.
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.at
    }

    /// Opens the loaded file as a model, which owns its bytes and keeps their hash:
    /// [`Error::File`] if fewer came than the length, and the errors of opening it.
    pub fn finish(self) -> Result<Box<dyn Model>, Error> {
        let (bytes, sha256) = self.into_bytes()?;
        crate::model::open(bytes, sha256)
    }

    /// The file's bytes and their hash, without opening it (`Error::File` if fewer came than the
    /// length): for looking into GGUFs this engine can't run.
    #[cfg(feature = "validation")]
    pub fn finish_bytes(self) -> Result<(Vec<u8>, Sha256), Error> {
        self.into_bytes()
    }

    fn into_bytes(self) -> Result<(Vec<u8>, Sha256), Error> {
        if self.at != self.buf.len() {
            return Err(Error::File);
        }
        Ok((self.buf, Sha256(self.sha.finalize().into())))
    }
}

/// A GGUF file's bytes already in memory, opened as by a [`Loader`] given them in one chunk.
pub fn open(bytes: Vec<u8>) -> Result<Box<dyn Model>, Error> {
    Loader::whole(bytes).finish()
}
