//! The Likely Library's engine: the forward pass, the arithmetic coder and the tokenizer,
//! compiled natively and to WASM. See `docs/DESIGN.md`, *Engine*.

#![no_std]

/// The engine's version, as recorded in an edition.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
