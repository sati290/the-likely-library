//! [`Error`]: what the API reports, without the parser's detail.

use core::fmt;

use crate::gguf;

/// Why a model couldn't be opened, an address read, or a decoder, encoder or find started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Not a GGUF file this engine can read.
    File,
    /// A character in an address that is neither an address character (`0-9`, `a-v`) nor a
    /// separator.
    Address(char),
    /// A model this engine can't run (its architecture, shape, tensor types or tokenizer).
    Unsupported,
    /// A token cap of 0, or past the context the model was trained for.
    Cap,
    /// A text with more tokens than the cap: no document holds it.
    TooLong { tokens: usize },
    /// A decoder's or encoder's buffers couldn't be allocated (docs/decisions/0052-only-find-slot-fallible.md).
    Memory,
}

impl Error {
    /// The variant's name (`File`, `Address`, …): what the WASM API names its errors by.
    pub fn name(&self) -> &'static str {
        match self {
            Error::File => "File",
            Error::Address(_) => "Address",
            Error::Unsupported => "Unsupported",
            Error::Cap => "Cap",
            Error::TooLong { .. } => "TooLong",
            Error::Memory => "Memory",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File => write!(f, "not a GGUF file this engine can read"),
            Error::Address(c) => {
                write!(f, "\"{c}\" is not an address character (use 0-9, a-v)")
            }
            Error::Unsupported => write!(f, "a model this engine can't run"),
            Error::Cap => write!(f, "a token cap of 0, or past the model's context"),
            Error::TooLong { tokens } => {
                write!(f, "the text is {tokens} tokens, more than a document holds")
            }
            Error::Memory => write!(f, "not enough memory for a decoder or an encoder"),
        }
    }
}

impl From<gguf::Error> for Error {
    fn from(e: gguf::Error) -> Self {
        match e {
            gguf::Error::Missing(_) | gguf::Error::Wrong(_) | gguf::Error::Tensor(..) => {
                Error::Unsupported
            }
            _ => Error::File,
        }
    }
}
