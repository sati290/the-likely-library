//! [`Error`]: what the API reports, without the parser's detail.

use core::fmt;

use crate::gguf;

/// Why a model couldn't be opened or a decoder, encoder or find started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Not a GGUF file this engine can read.
    File,
    /// A model this engine can't run (its architecture, shape, tensor types or tokenizer).
    Unsupported,
    /// Not enough memory for the model.
    Memory,
    /// A token cap of 0, or past the context the model was trained for.
    Cap,
    /// A text with more tokens than the cap: no document holds it.
    TooLong { tokens: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File => write!(f, "not a GGUF file this engine can read"),
            Error::Unsupported => write!(f, "a model this engine can't run"),
            Error::Memory => write!(f, "not enough memory for the model"),
            Error::Cap => write!(f, "a token cap of 0, or past the model's context"),
            Error::TooLong { tokens } => {
                write!(f, "the text is {tokens} tokens, more than a document holds")
            }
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
