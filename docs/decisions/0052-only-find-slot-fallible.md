# 0052. Only find's slot fails softly; any other failure gets a new worker

Status: accepted (2026-12-10) · Topic: engine · Supersedes: [0042](0042-failed-load-new-instance.md) · Superseded by: —

**Decision:** making a decoder or an encoder allocates its buffers fallibly (`bytemuck`'s
`try_zeroed_vec`), and fails as `Memory` if they can't be allocated. Nothing else in the engine
does: any other failed allocation aborts, and the WASM instance traps; a stack overflow counts as a
trap too. The worker keeps going after only one failure, a find whose slot can't be made: the open document stays as it was, and every later find fails as
`Memory` straight away. A trap kills the worker: the job that trapped and every one after it fail
as `Trap`. A failed load, whatever the cause, goes to an error screen, and its retry runs in a new
Web Worker; so does the app after a trap, which loads again and reopens the address. A worker
loads once (kept from 0042).

**Why:**
- What fails is one large request. Find's slot is about 54 MB at once ([0049](0049-find-slot-on-demand.md)),
  so when memory can't grow by that much, small allocations can still be met. Reading needs none
  of any size: the decoder's buffers are made at load, and a token allocates a few bytes. So the
  reader keeps reading, and keeps their place, which a restart would decode again from the first
  token.
- The rest is either at load, where a failure means the error screen anyway, or a few KB (a
  find's tokens, an address), where making the engine fallible throughout buys nothing a restart
  doesn't.
- The decoder shares the slot's allocation, so a load short of memory is named `Memory` for the
  error screen rather than an unnamed trap, at no extra cost.
- Every later find fails at once because WASM memory never shrinks: what didn't fit won't.
- A trap leaves the instance unusable, and nothing short of a new one recovers it. So does a stack
  overflow, which unwinds past the engine without restoring its stack pointer; browsers throw it
  as a `RangeError` or, in Firefox, an `InternalError`, not a `RuntimeError`. A new worker
  rather than a new instance in the same worker (0042's plan): it also clears the worker's own
  state, and the engine's 470 KB `.wasm` comes from the browser's caches.
- Zeroed by the allocator through `bytemuck`'s `try_zeroed_vec`, as `vec![0; n]` was: no `unsafe` in
  the engine ([0035](0035-no-unsafe-engine.md)), no 50 MB of zeros written, and a KV cache's pages
  stay uncommitted until a document reaches them. So `bytemuck` now builds on every target, not
  for WASM only as in 0035.

**Rejected:**
- **`try_reserve_exact`, then `resize`:** writes every byte, committing the whole cache at once.
- **Growing `WebAssembly.Memory` by the slot's size first, from the worker:** a failed `grow`
  throws rather than traps, but Rust's allocator grows memory itself and never uses pages grown
  outside it, so every reader who finds would pay about 54 MB twice.
- **Every allocation fallible:** `try_` through the tokenizer and the coder for allocations of a
  few KB, which only fail when a restart is the answer anyway.
- **Nothing fallible, trap and restart for find too:** the reader loses their place for a find
  that still can't run.
- **Retrying in the same instance** (from 0042): relies on the allocator reusing the freed pages
  exactly, which nothing guarantees, and a failure halfway through could leave state the next load
  sees.
- **Re-instantiating the compiled module in the same worker** (0042's plan): no cheaper in
  practice, and the worker's own state would have to be reset by hand.
