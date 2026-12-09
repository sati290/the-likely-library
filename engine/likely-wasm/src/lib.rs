//! The engine built for WASM. By default, the wasm-bindgen API that `tools/engine.py` builds for the
//! app: an edition's engine is this `.wasm` with its glue
//! (docs/decisions/0047-engine-wasm-and-glue-per-edition.md). With the `raw` feature instead, the
//! spike's raw exports for the bench page ([`raw`]).

// The browser's build is SIMD128 only (docs/decisions/0044-wasm-simd128-only.md): a `RUSTFLAGS`
// in the environment replaces `.cargo/config.toml`'s, so fail rather than build scalar.
#[cfg(all(
    target_arch = "wasm32",
    target_os = "unknown",
    not(target_feature = "simd128")
))]
compile_error!(
    "the browser's build needs SIMD128: build from engine/ (.cargo/config.toml turns it on), \
     with no RUSTFLAGS set, or with -C target-feature=+simd128 in them"
);

#[cfg(feature = "raw")]
pub mod raw;

/// The wasm-bindgen API: for now only enough to show the app loads an edition's engine.
#[cfg(not(feature = "raw"))]
mod bindgen {
    use wasm_bindgen::prelude::wasm_bindgen;

    /// The engine's crate version.
    #[wasm_bindgen(js_name = engineVersion)]
    pub fn engine_version() -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }
}
