//! The engine built for WASM, with raw `extern "C"` exports for the bench page and the Deno runner
//! (`engine/web/`). One model and one state per instance, single-threaded. Phase 3 replaces this with
//! `wasm-bindgen` and the worker.
//!
//! Protocol: `alloc(len)` returns where to write the GGUF; `load(ptr, len, max_ctx, batch)` parses
//! it and allocates the KV cache and scratch for `batch` tokens at once (0 on success); then
//! `step(token)` returns a pointer to the logits (`vocab()` f32s), `reset()` starts a new document,
//! `fingerprint(steps)` runs the greedy logit fingerprint from token 0 (the CLI's `likely
//! fingerprint`), and `prefill(n, batch)` runs `n` tokens in batches (find's batched prefill).

use std::cell::UnsafeCell;

use likely_engine::{Error, Model, Serial, State};

/// The model and its one state.
type Loaded = (Box<dyn Model<'static>>, Box<dyn State>);

struct Global(UnsafeCell<Option<Loaded>>);
// Safety: WASM here is single-threaded.
unsafe impl Sync for Global {}
static ENGINE: Global = Global(UnsafeCell::new(None));

fn engine() -> &'static mut Loaded {
    // Safety: single-threaded, and no export holds a reference across calls.
    unsafe { (*ENGINE.0.get()).as_mut().expect("load first") }
}

/// A buffer of `len` bytes that lives for the rest of the instance (the weights).
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    vec![0u8; len].leak().as_mut_ptr()
}

/// Parses the GGUF at `ptr` and opens its model, with a state for `max_ctx` positions taking up
/// to `batch` tokens at once (at least 1). 0 on success, 1 for a bad file, 2 for a model the
/// engine can't run.
///
/// # Safety
/// `ptr` and `len` must come from one `alloc(len)` call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn load(ptr: *const u8, len: usize, max_ctx: usize, batch: usize) -> u32 {
    // Safety: `ptr` came from `alloc(len)` and is never freed.
    let buf: &'static [u8] = unsafe { std::slice::from_raw_parts(ptr, len) };
    match likely_engine::open(buf) {
        Ok(m) => {
            let st = m.batched_state(max_ctx, batch.max(1));
            unsafe { *ENGINE.0.get() = Some((m, st)) };
            0
        }
        Err(Error::File) => 1,
        Err(_) => 2,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn vocab() -> u32 {
    engine().0.cfg().vocab as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn reset() {
    engine().1.reset();
}

#[unsafe(no_mangle)]
pub extern "C" fn step(token: u32) -> *const f32 {
    engine().1.step(token, &Serial).as_ptr()
}

/// The logit fingerprint over `steps` steps (`likely_engine::fingerprint`).
#[unsafe(no_mangle)]
pub extern "C" fn fingerprint(steps: u32) -> u32 {
    let (fp, _last) = likely_engine::fingerprint(&mut *engine().1, steps as usize, &Serial);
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
        st.step_batch(&tokens[..k], &Serial);
        left -= k;
    }
    0
}

/// 1 if built with SIMD128 kernels.
#[unsafe(no_mangle)]
pub extern "C" fn simd() -> u32 {
    cfg!(target_feature = "simd128") as u32
}
