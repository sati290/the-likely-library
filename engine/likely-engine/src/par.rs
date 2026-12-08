//! Threads, from the outside: the engine is `no_std`, so whoever runs it (the CLI, later the WASM
//! worker) says how to run independent jobs. The engine only ever splits work whose results don't
//! depend on the split (matvec rows, attention heads), so any thread count gives the same bits.
//! Each job is handed the slices it writes, so no two jobs share one (docs/spec/engine.md#crates).

use alloc::vec::Vec;

/// Jobs over disjoint parts of the engine's buffers.
pub trait Parallel: Sync {
    fn threads(&self) -> usize;
    /// Runs `f(j, &mut parts[j·per..][..per])` for every job `j` (the last one's share may be
    /// shorter), in any order or at once, and returns when all are done. `per` is at least 1.
    fn for_each(
        &self,
        parts: &mut [&mut [f32]],
        per: usize,
        f: &(dyn Fn(usize, &mut [&mut [f32]]) + Sync),
    );
}

/// One thread.
pub struct Serial;

impl Parallel for Serial {
    fn threads(&self) -> usize {
        1
    }
    fn for_each(
        &self,
        parts: &mut [&mut [f32]],
        per: usize,
        f: &(dyn Fn(usize, &mut [&mut [f32]]) + Sync),
    ) {
        for (j, p) in parts.chunks_mut(per).enumerate() {
            f(j, p);
        }
    }
}

/// The first `n` rows of `row` values in `buf`, cut into columns of `per` values (the last may be
/// narrower): the parts for [`Parallel::for_each`] with `per = n`, column `j`'s pieces of rows
/// `0..n` being job `j`'s.
pub(crate) fn columns(buf: &mut [f32], n: usize, row: usize, per: usize) -> Vec<&mut [f32]> {
    let jobs = row.div_ceil(per);
    let mut parts: Vec<&mut [f32]> = (0..jobs * n).map(|_| Default::default()).collect();
    for (t, r) in buf[..n * row].chunks_exact_mut(row).enumerate() {
        for (j, piece) in r.chunks_mut(per).enumerate() {
            parts[j * n + t] = piece;
        }
    }
    parts
}
