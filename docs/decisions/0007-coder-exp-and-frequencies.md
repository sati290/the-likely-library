# 0007. Our own f64 `exp`, a frequency floor of 1, totals up to 2²⁴

Status: accepted · Topic: coder · Supersedes: — · Superseded by: —

**Decision:** logits become frequencies through our own f64 `exp` (only `+ − × ÷` and rounding),
with every token given at least 1 and totals of up to 2²⁴.

**Why:**
- `Math.exp` may differ between browsers (the POC found it) and libm between platforms.
- A floor of 1 makes every sequence reachable. At 2²⁴ the floor reserves V / 2²⁴ ≈ 0.3% of the
  space; 16-bit totals would give ~75% of it to the floor with a 49k vocabulary.

**Evidence:** [research/poc.md](../research/poc.md)
