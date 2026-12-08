//! The dev edition's 135M Q8_0 GGUF, for the ignored tests that need it (`#[path]`-included): where
//! to get it and how CI does, engine/README.md. Golden values are for the hash pinned in
//! `editions/dev.toml`.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The file's bytes, read once for all tests.
pub fn gguf() -> &'static [u8] {
    static B: OnceLock<Vec<u8>> = OnceLock::new();
    B.get_or_init(|| {
        let path = std::env::var_os("LIKELY_GGUF")
            .map(PathBuf::from)
            .unwrap_or_else(default_path);
        read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    })
}

/// `.cache/weights/` in the repo. Under wasmtime, relative to the package (the tests' working
/// directory), which the runner's `--dir` (`.cargo/config.toml`) makes readable.
fn default_path() -> PathBuf {
    let root = if cfg!(target_family = "wasm") {
        PathBuf::from("../..")
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    };
    root.join(".cache/weights/SmolLM2-135M-Q8_0.gguf")
}

/// In 1 MiB reads: wasmtime 51 fails one read of the whole file (WASI errno 48, `Out of memory`).
fn read(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0; f.metadata()?.len() as usize];
    for chunk in buf.chunks_mut(1 << 20) {
        f.read_exact(chunk)?;
    }
    Ok(buf)
}
