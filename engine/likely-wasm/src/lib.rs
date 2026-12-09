//! The engine built for WASM, with raw `extern "C"` exports for the bench page and the Deno runner
//! (`engine/web/`). One model and one state per instance, single-threaded. Phase 3 replaces this with
//! `wasm-bindgen` and the worker.
//!
//! Protocol: the GGUF is streamed in (docs/decisions/0036-load-caller-buffer.md): `begin(len)` allocates
//! its buffer and returns where it is, then after each chunk written there in order `filled(n)`
//! hashes it; then
//! `load(max_ctx, batch)` parses it and allocates the KV cache and scratch for `batch` tokens at
//! once (0 on success), and `sha256()` points to the file's hash; then
//! `step(token)` returns a pointer to the logits (`vocab()` f32s), `reset()` starts a new document,
//! `fingerprint(steps)` runs the greedy logit fingerprint from token 0 (the CLI's `likely
//! fingerprint`), and `prefill(n, batch)` runs `n` tokens in batches (find's batched prefill).
//!
//! With the `bindgen` feature, the wasm-bindgen API ([`bindgen`]) that `tools/engine.py` builds for
//! the app: an edition's engine is this `.wasm` with its glue
//! (docs/decisions/0047-engine-wasm-and-glue-per-edition.md).

use std::cell::UnsafeCell;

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

use likely_engine::{Error, Loader, Model, State};

/// The model, its one state, and the file's SHA-256.
type Loaded = (Box<dyn Model>, Box<dyn State>, [u8; 32]);

/// The instance's one load, then its engine.
enum Engine {
    None,
    Loading(Loader),
    Loaded(Loaded),
}

struct Global(UnsafeCell<Engine>);
// Safety: WASM here is single-threaded.
unsafe impl Sync for Global {}
static ENGINE: Global = Global(UnsafeCell::new(Engine::None));

fn global() -> &'static mut Engine {
    // Safety: single-threaded, and no export holds a reference across calls.
    unsafe { &mut *ENGINE.0.get() }
}

fn loading() -> &'static mut Loader {
    match global() {
        Engine::Loading(l) => l,
        _ => panic!("begin first"),
    }
}

fn engine() -> &'static mut Loaded {
    match global() {
        Engine::Loaded(e) => e,
        _ => panic!("load first"),
    }
}

/// Starts loading a GGUF of `len` bytes: allocates its buffer, once per instance, and returns
/// where it starts (it never moves); null if there isn't the memory.
#[unsafe(no_mangle)]
pub extern "C" fn begin(len: usize) -> *mut u8 {
    assert!(matches!(global(), Engine::None), "one load per instance");
    let Some(buf) = zeroed(len) else {
        return std::ptr::null_mut();
    };
    *global() = Engine::Loading(Loader::new(buf));
    loading().spare().as_mut_ptr()
}

/// `len` zero bytes, or `None` if there isn't the memory. Zeroed by the allocator, which skips the
/// work on fresh pages (WASM's grown memory), where `vec![0; len]` would abort and a resize would
/// write every byte.
fn zeroed(len: usize) -> Option<Vec<u8>> {
    if len == 0 {
        return Some(Vec::new());
    }
    let layout = std::alloc::Layout::array::<u8>(len).ok()?;
    // Safety: `layout` isn't zero-sized.
    let p = unsafe { std::alloc::alloc_zeroed(layout) };
    if p.is_null() {
        return None;
    }
    // Safety: `p` was allocated by the global allocator with this layout, and its `len` bytes are
    // initialized (zero).
    Some(unsafe { Vec::from_raw_parts(p, len, len) })
}

/// The next `n` bytes of the buffer are written: hashes them. 0 on success, 1 if `n` is past the
/// end (then nothing moves).
#[unsafe(no_mangle)]
pub extern "C" fn filled(n: usize) -> u32 {
    loading().filled(n).map_or(1, |()| 0)
}

/// Parses the loaded GGUF and opens its model, with a state for `max_ctx` positions taking up to
/// `batch` tokens at once (at least 1). 0 on success, 1 for a bad or short file, 2 for a model the
/// engine can't run.
#[unsafe(no_mangle)]
pub extern "C" fn load(max_ctx: usize, batch: usize) -> u32 {
    let Engine::Loading(l) = std::mem::replace(global(), Engine::None) else {
        panic!("begin first");
    };
    match l.finish() {
        Ok(m) => {
            let st = m.batched_state(max_ctx, batch.max(1));
            let sha256 = m.sha256().0;
            *global() = Engine::Loaded((m, st, sha256));
            0
        }
        Err(Error::File) => 1,
        Err(_) => 2,
    }
}

/// The loaded file's SHA-256: 32 bytes.
#[unsafe(no_mangle)]
pub extern "C" fn sha256() -> *const u8 {
    engine().2.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn vocab() -> u32 {
    engine().0.config().vocab as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn reset() {
    engine().1.reset();
}

#[unsafe(no_mangle)]
pub extern "C" fn step(token: u32) -> *const f32 {
    engine().1.step(token).as_ptr()
}

/// The logit fingerprint over `steps` steps (`likely_engine::fingerprint`).
#[unsafe(no_mangle)]
pub extern "C" fn fingerprint(steps: u32) -> u32 {
    let (fp, _last) = likely_engine::fingerprint(&mut *engine().1, steps as usize);
    fp.0
}

/// Runs `n` more tokens (any: speed doesn't depend on them) in batches of `batch`, up to `load`'s.
/// 0 on success, 1 for a bad batch; traps if the KV cache fills, as `step` does.
#[unsafe(no_mangle)]
pub extern "C" fn prefill(n: u32, batch: u32) -> u32 {
    let st = &mut engine().1;
    let batch = batch as usize;
    if batch == 0 || batch > st.batch() {
        return 1;
    }
    let mut tokens = vec![0u32; batch];
    let mut left = n as usize;
    while left > 0 {
        let k = left.min(batch);
        for (i, t) in tokens[..k].iter_mut().enumerate() {
            *t = (left + i) as u32 % 1000 + 1;
        }
        st.step_batch(&tokens[..k]);
        left -= k;
    }
    0
}

/// The wasm-bindgen API: for now only enough to show the app loads an edition's engine.
#[cfg(feature = "bindgen")]
pub mod bindgen {
    use wasm_bindgen::prelude::wasm_bindgen;

    /// The engine's crate version.
    #[wasm_bindgen(js_name = engineVersion)]
    pub fn engine_version() -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }
}
