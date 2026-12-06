//! Documents and their addresses (ENGINE.md, *API*): a [`Decoder`] turns an address into its
//! document and an [`Encoder`] a text into its address, one token per step. Each is made by a
//! model and owns everything it uses (its state, the tokenizer, its cap), so any number of them
//! can run, interleaved or on several threads, and none affects another. The document rules
//! (DESIGN.md, *Mapping*) live here, so every caller shares them.

mod decoder;
mod encoder;

pub use decoder::Decoder;
pub use encoder::Encoder;

use crate::coder::Address;

/// The edition's token cap: a document ends at end-of-text or after this many tokens.
pub const CAP: usize = 4096;

/// End-of-text (`<|endoftext|>`): the token every document starts from, and the one that ends it.
pub const EOT: u32 = 0;

/// How a document ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The model chose end-of-text.
    Eot,
    /// The token cap was reached.
    Cap,
}

/// One decoded token: its id, its bytes (part of a UTF-8 character, possibly; none for
/// end-of-text), and its probability as the coder saw it, `freq / total` (its cost in bits is
/// `log2(total / freq)`: display only, so left to the caller).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token<'d> {
    pub id: u32,
    pub bytes: &'d [u8],
    pub freq: u32,
    pub total: u64,
}

/// What [`Encoder::step`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The shortest address of the text's standard tokenization.
    pub address: Address,
    /// Its tokens, end-of-text not counted.
    pub tokens: usize,
    /// Whether bytes no token has were left out (DESIGN.md, *Mapping*): the address is then the
    /// text's without them.
    pub dropped: bool,
}
