//! Threads, from the outside: the engine is `no_std`, so whoever runs it (the CLI, later the WASM
//! worker) says how to run independent jobs. The engine only ever splits work whose results don't
//! depend on the split (matvec rows, attention heads), so any thread count gives the same bits.

/// Runs `f(0)`, …, `f(n − 1)`, in any order or at once, and returns when all are done.
pub trait Parallel: Sync {
    fn threads(&self) -> usize;
    fn for_each(&self, n: usize, f: &(dyn Fn(usize) + Sync));
}

/// One thread.
pub struct Serial;

impl Parallel for Serial {
    fn threads(&self) -> usize {
        1
    }
    fn for_each(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
        for i in 0..n {
            f(i);
        }
    }
}

/// A pointer jobs may share, each writing only its own part.
#[derive(Clone, Copy)]
pub(crate) struct SyncPtr<T>(pub *mut T);
unsafe impl<T> Send for SyncPtr<T> {}
unsafe impl<T> Sync for SyncPtr<T> {}

impl<T> SyncPtr<T> {
    #[inline(always)]
    pub fn get(self) -> *mut T {
        self.0
    }
}
