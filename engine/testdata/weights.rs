//! The dev edition's 135M Q8_0 GGUF, for the ignored tests that need it (`#[path]`-included): where
//! to get it and how CI does, engine/README.md. Golden values are for the hash pinned in
//! `editions/dev.toml`, which loading checks.

use std::path::PathBuf;
use std::sync::OnceLock;

use likely_engine::Model;

/// A GGUF's `sha256` in `editions/dev.toml`: the first after its name.
pub fn pinned_sha256(name: &str) -> &'static str {
    let toml = include_str!("../../editions/dev.toml");
    let gguf = &toml[toml
        .find(&format!("name = \"{name}\""))
        .expect("in dev.toml")..];
    let at = gguf.find("sha256 = \"").expect("a sha256") + 10;
    &gguf[at..at + 64]
}

/// The model, streamed in once for all tests, its hash checked.
pub fn model() -> &'static dyn Model {
    static M: OnceLock<Box<dyn Model>> = OnceLock::new();
    &**M.get_or_init(|| {
        let path = std::env::var_os("LIKELY_GGUF")
            .map(PathBuf::from)
            .unwrap_or_else(default_path);
        let m = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(
            m.sha256().to_string(),
            pinned_sha256("SmolLM2-135M-Q8_0"),
            "{}: not the dev edition's GGUF",
            path.display()
        );
        m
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

/// Streamed in (docs/decisions/0050-load-write-chunks.md), in 1 MiB reads: wasmtime 51 fails one read of
/// the whole file (WASI errno 48, `Out of memory`).
fn load(path: &std::path::Path) -> Result<Box<dyn Model>, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len() as usize;
    let mut l = likely_engine::Loader::new(vec![0; len]);
    let mut chunk = vec![0; 1 << 20];
    while l.remaining() > 0 {
        let n = l.remaining().min(chunk.len());
        let c = &mut chunk[..n];
        f.read_exact(c).map_err(|e| e.to_string())?;
        l.write(c).map_err(|e| e.to_string())?;
    }
    l.finish().map_err(|e| e.to_string())
}
