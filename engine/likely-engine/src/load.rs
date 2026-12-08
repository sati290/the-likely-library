//! [`Load`]: the GGUF streamed into one buffer allocated up front, hashed with SHA-256 on the way
//! (docs/spec/model.md#gguf).

use alloc::alloc::{Layout, alloc_zeroed};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use sha2::{Digest, Sha256};

use crate::Error;

/// A load in progress: a buffer of the file's length, filled from the front and hashed as it
/// fills. Write the next bytes into [`Load::spare`], mark them with [`Load::filled`], then
/// [`Load::finish`].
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

impl Loaded {
    /// The hash as 64 lowercase hex digits, as `sha256sum` and the edition record write it.
    pub fn sha256_hex(&self) -> String {
        let mut s = String::with_capacity(64);
        for b in self.sha256 {
            let _ = write!(s, "{b:02x}");
        }
        s
    }
}

impl Load {
    /// Allocates the buffer for a file of `len` bytes, once: `Error::Memory` if it can't.
    pub fn new(len: usize) -> Result<Load, Error> {
        Ok(Load {
            buf: zeroed(len)?,
            at: 0,
            sha: Sha256::new(),
        })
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

/// `len` zero bytes, or `Error::Memory`. Zeroed by the allocator, which skips the work on fresh
/// pages (WASM's grown memory, the OS's), where `vec![0; len]` would abort and a resize would
/// write every byte.
fn zeroed(len: usize) -> Result<Vec<u8>, Error> {
    if len == 0 {
        return Ok(Vec::new());
    }
    let layout = Layout::array::<u8>(len).map_err(|_| Error::Memory)?;
    // Safety: `layout` isn't zero-sized.
    let p = unsafe { alloc_zeroed(layout) };
    if p.is_null() {
        return Err(Error::Memory);
    }
    // Safety: `p` was allocated by the global allocator with this layout, and its `len` bytes are
    // initialized (zero).
    Ok(unsafe { Vec::from_raw_parts(p, len, len) })
}
