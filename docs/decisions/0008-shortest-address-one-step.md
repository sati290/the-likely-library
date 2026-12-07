# 0008. The shortest address in one step

Status: accepted · Topic: coder · Supersedes: — · Superseded by: —

**Decision:** the shortest address is computed directly as the point with the fewest bits in the
final interval (the bits both bounds share, then a 1), once, after the last token.

**Why:**
- It is the arithmetic coder's usual final output. The coder keeps the interval exact rather than
  emitting bits as they settle, so it picks this once.
- `coder.js` finds the same point by trying every length in turn, quadratic in the interval's bits
  (tens of kilobits at the cap).

**Rejected:**
- A binary search on the length: the same result in about 17 steps of that cost, where the direct
  formula needs one.
