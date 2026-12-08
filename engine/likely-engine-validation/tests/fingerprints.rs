//! The logit fingerprint (docs/spec/validation.md#tools) over 256, 1,024 and 4,096 greedy steps
//! from token 0 on the dev edition's 135M Q8_0 GGUF (`testdata/weights.rs`). Ignored by default,
//! as they need the download; CI runs them natively and under wasmtime, as the drift check, all but
//! the 4,096 one (docs/spec/validation.md#tests).
//!
//! Each changes only with the engine's numerics (then it's a new edition,
//! docs/spec/editions.md#what-an-edition-is) or the weights: the fingerprint and the last token.

use likely_engine::{Model, fingerprint, open};

#[path = "../../testdata/weights.rs"]
mod weights;

fn check(steps: usize, want: (u32, u32)) {
    let m: Box<dyn Model<'static>> = open(weights::gguf()).unwrap();
    let mut st = m.state(steps);
    let (fp, last) = fingerprint(&mut *st, steps);
    assert_eq!((fp.0, last), want, "{steps} steps: {fp}, last {last}");
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn logit_fingerprint_256() {
    check(256, (0x0ba8_bea3, 260));
}

#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn logit_fingerprint_1024() {
    check(1024, (0xea85_2a58, 3097));
}

/// The whole cap: CI skips it, as it takes minutes under wasmtime (engine/README.md).
#[test]
#[ignore = "needs the 135M Q8_0 GGUF"]
fn logit_fingerprint_4096() {
    check(4096, (0x26a6_fec8, 2684));
}
