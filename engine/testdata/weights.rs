//! The dev edition's 135M Q8_0 GGUF, for the tests that need it (`#[path]`-included; they are
//! `#[ignore]`d): `$LIKELY_GGUF` natively, else `.cache/weights/SmolLM2-135M-Q8_0.gguf` in the repo
//! (`tools/weights.py download` or `build`). Under wasmtime only the latter, which the runner's
//! `--dir` (`.cargo/config.toml`) makes readable. Golden values are for the hash pinned in
//! `editions/dev.toml`; CI downloads that file and checks it.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The file's bytes, read once for all tests.
pub fn gguf() -> &'static [u8] {
    static B: OnceLock<Vec<u8>> = OnceLock::new();
    B.get_or_init(|| {
        // Relative to the package, the tests' working directory (natively and under wasmtime).
        let path = std::env::var_os("LIKELY_GGUF")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("../../.cache/weights/SmolLM2-135M-Q8_0.gguf"));
        read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    })
}

/// In 1 MiB reads: wasmtime fails one read of the whole file (`Out of memory`).
fn read(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0; f.metadata()?.len() as usize];
    for chunk in buf.chunks_mut(1 << 20) {
        f.read_exact(chunk)?;
    }
    Ok(buf)
}
