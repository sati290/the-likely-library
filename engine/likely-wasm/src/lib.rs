//! The engine built for WASM, with raw `extern "C"` exports for the bench page and the Deno runner
//! (`engine/web/`). One model and one state per instance, single-threaded. Phase 3 replaces this with
//! `wasm-bindgen` and the worker.
//!
//! Protocol: `alloc(len)` returns where to write the GGUF; `load(ptr, len, max_ctx)` parses it and
//! allocates the KV cache (0 on success); then `step(token)` returns a pointer to the logits
//! (`vocab()` f32s), `reset()` starts a new document, `fingerprint(steps)` runs the greedy logit
//! fingerprint from token 0 (the CLI's `likely fingerprint`). `prefill(reset, n, batch)` times the
//! batched prefill: `n` tokens in batches, on a second state made on its first call.

use std::cell::UnsafeCell;

use likely_engine::{Error, Model, Serial, State};

/// The most tokens per batch `prefill` takes.
const MAX_BATCH: usize = 32;

/// What `load` made.
struct Loaded {
    model: Box<dyn Model<'static>>,
    st: Box<dyn State>,
    max_ctx: usize,
    /// `prefill`'s state, for batches of up to [`MAX_BATCH`], and its position.
    batched: Option<(Box<dyn State>, usize)>,
}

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

/// Parses the GGUF at `ptr` and opens its model. 0 on success, 1 for a bad file, 2 for a model
/// the engine can't run.
///
/// # Safety
/// `ptr` and `len` must come from one `alloc(len)` call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn load(ptr: *const u8, len: usize, max_ctx: usize) -> u32 {
    // Safety: `ptr` came from `alloc(len)` and is never freed.
    let buf: &'static [u8] = unsafe { std::slice::from_raw_parts(ptr, len) };
    match likely_engine::open(buf) {
        Ok(model) => {
            let st = model.state(max_ctx);
            let l = Loaded {
                model,
                st,
                max_ctx,
                batched: None,
            };
            unsafe { *ENGINE.0.get() = Some(l) };
            0
        }
        Err(Error::File) => 1,
        Err(_) => 2,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn vocab() -> u32 {
    engine().model.cfg().vocab as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn reset() {
    engine().st.reset();
}

#[unsafe(no_mangle)]
pub extern "C" fn step(token: u32) -> *const f32 {
    engine().st.step(token, &Serial).as_ptr()
}

/// The logit fingerprint over `steps` steps (`likely_engine::fingerprint`).
#[unsafe(no_mangle)]
pub extern "C" fn fingerprint(steps: u32) -> u32 {
    let (fp, _last) = likely_engine::fingerprint(&mut *engine().st, steps as usize, &Serial);
    fp.0
}

/// Runs `n` more tokens (any: speed doesn't depend on them) in batches of `batch` (1 to 32) on
/// the batched state, from position 0 if `reset` isn't 0. Its KV cache is `load`'s size. 0 on
/// success, 1 for a bad batch or a full cache.
#[unsafe(no_mangle)]
pub extern "C" fn prefill(reset: u32, n: u32, batch: u32) -> u32 {
    let e = engine();
    let (n, batch) = (n as usize, batch as usize);
    let (st, pos) = e
        .batched
        .get_or_insert_with(|| (e.model.batched_state(e.max_ctx, MAX_BATCH), 0));
    if reset != 0 {
        st.reset();
        *pos = 0;
    }
    if batch == 0 || batch > MAX_BATCH || *pos + n > e.max_ctx {
        return 1;
    }
    let tokens: Vec<u32> = (*pos..*pos + n).map(|t| (t % 1000) as u32 + 1).collect();
    for chunk in tokens.chunks(batch) {
        st.step_batch(chunk, &Serial);
    }
    *pos += n;
    0
}

/// 1 if built with SIMD128 kernels.
#[unsafe(no_mangle)]
pub extern "C" fn simd() -> u32 {
    cfg!(target_feature = "simd128") as u32
}
