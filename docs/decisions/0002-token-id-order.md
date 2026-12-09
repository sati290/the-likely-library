# 0002. Sub-intervals in token-id order, no browsing order

Status: accepted · Topic: library · Supersedes: — · Superseded by: —

**Decision:** sub-intervals are laid out in token-id order, and there is no ordering of addresses
to browse (no first page, no "next address").

**Why:**
- Every ordering tried was unrelated to likelihood: once an address's bits are used up, the
  point's position in the shrinking interval behaves like a random number.
- Token-id order is the simplest layout and needs no sort per step.

**Rejected** (built and measured; code at git tag `experiments-snapshot`):
- **Page ordering (First / Prev / Next):** addresses ordered shortlex over canonical bitstrings (the
  points 0, ½, ¼, ¾, ⅛, …). Positions 1–23 cost 1,100–2,500 bits, the same as random pages.
  Neighbouring long addresses differ only in the last token or two, and neighbouring short ones
  are unrelated samples, so neither is worth browsing.
- **Interval addressing:** the address as the dyadic interval `[v/2ⁿ, (v+1)/2ⁿ)`, the page holding
  only the tokens the whole interval agrees on, so cost never exceeds address length. Round trips
  were exact and addresses only a few bits over the cost, but the order starts with fragments, and
  a full 256-token page needs 800+ address bits. Dropped with the ordering.
- **Probability-sorted layout:** sub-intervals by descending frequency, so the empty address became
  the greedy page (256 tokens for 127.6 bits, repetitive). Every other address was still a random
  sample; without an ordering it changes one address, for about 3 ms per step.
- **Other codes (not built):** Huffman (whole-bit codes add an estimated 10–25% to address length);
  rank + Elias-gamma (ignores actual probabilities, but browsers would only need to agree on the
  ranking: a fallback if cross-browser determinism had proved fragile); exact likelihood order (no
  random access).

**Evidence:** [research/poc.md](../research/poc.md)
