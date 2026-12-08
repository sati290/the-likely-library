# The coder

The arithmetic coder over exact integers, driven by the model's logits: its procedure and
constants, which with the edition's test vectors define it.

## What it guarantees

- **Consistent with itself on every platform:** the edition's test vectors define it. It keeps the
  POC's algorithm and constants (`poc/coder.js`, `poc/library.js`), so `coder.js` is an
  independent test oracle for the port, but matching it is not a requirement. Why:
  [0006](../decisions/0006-exact-bigint-coder.md).
- **Every token gets a frequency of at least 1,** so every sequence is reachable, with totals of up
  to 2²⁴. Why: [0007](../decisions/0007-coder-exp-and-frequencies.md).
- **Exact intervals** in arbitrary-precision integers: nothing is truncated except one division,
  done identically on both sides. The last symbol takes the remainder, so the sub-intervals tile
  the interval and **every point decodes**.
- **Fingerprint:** a 32-bit hash over every frequency table used, in order. Same fingerprint = same
  library; it is the cross-platform check and the self-test.

## Procedure

In `coder.rs`, model-free (the caller runs the forward pass); the exact interval uses `num-bigint`
0.5 (`no_std` + `alloc`). The coder's own types are `coder::{IntervalDecoder, IntervalEncoder}`:
one step per frequency table.

- **`exp(x)`, f64, for x ≤ 0:** `0` if x < −50. Otherwise `k = round(x × INV_LN2)` with JS
  `Math.round` semantics (nearest, **ties toward +∞**; Rust's `f64::round` rounds ties away from
  zero, so it differs on negative ties), `INV_LN2 = 1 / 0.6931471805599453`. Then
  `r = (x − k × LN2_HI) − k × LN2_LO` with `LN2_HI = 0.6931471803691238`,
  `LN2_LO = 1.9082149292705877e-10`; Horner over `1/n!` from n = 13 down to 0 (each `1/n!` is
  `1 / (n! as f64)`); times `2^k` from a table built by exact halving. Only `+ − × ÷` and rounding.
- **Logits → frequencies:** logits as f64; `m` = the max; `p_i = exp(l_i − m)`; `S = Σ p_i`
  summed in token-id order; `scale = (2²⁴ − V) / S` computed first; then
  `freq_i = 1 + floor(p_i × scale)`. The total `T = Σ freq_i ≤ 2²⁴`.
- **Exact interval:** `[low, low + range) / 2^K`, starting at `range = 2⁶⁴`, `K = 64`, in
  arbitrary-precision integers. Before each symbol, while `range < 2⁴⁰`, shift both up by 32 bits
  (`K += 32`). Nothing is ever truncated except `r = floor(range / T)`, done identically on both
  sides; sub-intervals in token-id order, each `freq_i × r` wide, the last taking the remainder.
- **Shortest address:** the point `v / 2ⁿ` with the fewest bits inside the final interval
  `[low, high) / 2^k`: empty if `low` = 0; otherwise, with `sh` = bit length of
  `(low − 1) XOR (high − 1)`, minus 1: `v = (high − 1) >> sh`, `n = k − sh` (the bits the two
  share, then a 1). Picked once, after the last token. Tested against trying every `n` in turn, on
  every interval of a small `k`. Why: [0008](../decisions/0008-shortest-address-one-step.md).
- **Fingerprint:** 32-bit FNV-1a (offset basis `0x811c9dc5`, prime `0x01000193`), XORing in each
  whole 32-bit frequency (not bytes), over every frequency table used, in order.

## Address text

The format is in [library.md#address](library.md#address). Written with the last character padded
with zero bits and trailing `0` characters dropped; read case-insensitively, skipping whitespace
and `- . : /`, with `n` = 5 × the characters read.
