//! Threads, from the outside: the engine is `no_std`, so whoever runs it (the CLI, later the WASM
//! worker) says how to run independent jobs. The engine only ever splits work whose results don't
//! depend on the split (matvec rows, attention heads), so any thread count gives the same bits.
//! Each job is handed the slices it writes, so no two jobs share one (docs/spec/engine.md#crates).

use alloc::vec::Vec;

/// A job: its index and the slices it writes.
pub type Job<'a> = dyn Fn(usize, &mut [&mut [f32]]) + Sync + 'a;

/// Jobs over disjoint parts of the engine's buffers.
pub trait Parallel: Sync {
    fn threads(&self) -> usize;
    /// Runs `f(j, jobs[j])` for every job `j`, in any order or at once, and returns when all are
    /// done.
    fn for_each(&self, jobs: &mut [&mut [&mut [f32]]], f: &Job);
}

/// One thread.
pub struct Serial;

impl Parallel for Serial {
    fn threads(&self) -> usize {
        1
    }
    fn for_each(&self, jobs: &mut [&mut [&mut [f32]]], f: &Job) {
        for (j, p) in jobs.iter_mut().enumerate() {
            f(j, p);
        }
    }
}

/// `n` threads' worth of jobs, run in reverse order: for tests, where the bits must not change.
#[cfg(any(test, feature = "validation"))]
pub struct Reversed(pub usize);

#[cfg(any(test, feature = "validation"))]
impl Parallel for Reversed {
    fn threads(&self) -> usize {
        self.0
    }
    fn for_each(&self, jobs: &mut [&mut [&mut [f32]]], f: &Job) {
        for (j, p) in jobs.iter_mut().enumerate().rev() {
            f(j, p);
        }
    }
}

/// The slices of a set of jobs, `per` consecutive ones each, built from the buffers' layouts.
pub(crate) struct Jobs<'a> {
    parts: Vec<&'a mut [f32]>,
    per: usize,
}

impl<'a> Jobs<'a> {
    /// The first `n` rows of `row` values in `buf`, cut into columns `width` wide (the last may be
    /// narrower): job `j` gets column `j` of each row, rows in order.
    pub fn columns(buf: &'a mut [f32], n: usize, row: usize, width: usize) -> Self {
        let jobs = row.div_ceil(width.max(1));
        let mut parts: Vec<&mut [f32]> = (0..jobs * n).map(|_| Default::default()).collect();
        // `row.max(1)`: no rows (`row` 0) means no jobs, not a panic.
        for (t, r) in buf[..n * row].chunks_exact_mut(row.max(1)).enumerate() {
            for (j, piece) in r.chunks_mut(width.max(1)).enumerate() {
                parts[j * n + t] = piece;
            }
        }
        Jobs { parts, per: n }
    }

    /// `first`'s `j`th slice put ahead of job `j`'s; one for each job.
    pub fn after(self, first: impl Iterator<Item = &'a mut [f32]>) -> Self {
        let (jobs, per) = (self.parts.len() / self.per, self.per);
        let mut rest = self.parts.into_iter();
        let mut parts = Vec::with_capacity(jobs * (per + 1));
        for s in first {
            parts.push(s);
            parts.extend(rest.by_ref().take(per));
        }
        assert_eq!(parts.len(), jobs * (per + 1));
        Jobs {
            parts,
            per: per + 1,
        }
    }

    /// Runs `f` on every job through `par`.
    pub fn run(&mut self, par: &dyn Parallel, f: &Job) {
        let mut jobs: Vec<_> = self.parts.chunks_mut(self.per).collect();
        par.for_each(&mut jobs, f);
    }
}
