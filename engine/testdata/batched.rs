//! Batched logits against one-token steps (docs/spec/editions.md#determinism-rules), shared by
//! `tests/tiny.rs` and `tests/real.rs`.

use likely_engine::{Model, Parallel, Serial};

/// `tokens` run one at a time, then in batches of each size in `batches` (on each of `pars`):
/// every token's logits must be the same bits.
pub fn assert_batched_matches(
    m: &dyn Model<'_>,
    tokens: &[u32],
    batches: &[usize],
    pars: &[&dyn Parallel],
) {
    let vocab = m.cfg().vocab;
    let mut st = m.state(tokens.len());
    let mut want = Vec::new();
    for &t in tokens {
        want.extend(st.step(t, &Serial).iter().map(|v| v.to_bits()));
    }
    for &batch in batches {
        let mut bst = m.batched_state(tokens.len(), batch);
        assert_eq!(bst.batch(), batch);
        for &par in pars {
            bst.reset();
            let mut got = Vec::new();
            for chunk in tokens.chunks(batch) {
                let l = bst.step_batch(chunk, par);
                assert_eq!(l.len(), chunk.len() * vocab);
                got.extend(l.iter().map(|v| v.to_bits()));
            }
            // Not assert_eq!: a mismatch would print millions of values.
            assert!(got == want, "batch {batch}");
        }
    }
}
