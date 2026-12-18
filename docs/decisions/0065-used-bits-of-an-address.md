# 0065. An address's used bits: the fewest whose every continuation opens its document

Status: accepted (2026-12-18) · Topic: coder · Supersedes: —

**Decision:** once a document has ended, the decoder reports how many leading bits of its address
it used: the fewest whose every continuation stays in the final interval, so decodes to the same
document. It reports bits, not characters: the caller rounds up to its own unit (whole base32
characters for the address box). It's computed in one step from the interval's bounds, as the shortest address is
([0008](0008-shortest-address-one-step.md)). The engine that exports it is `v1-rc2`'s, so the
deployed site can show it before the freeze ([0048](0048-deployed-site-on-v1-rc-editions.md)).

**Why:**
- It says what the reader can see: the characters after it can change or go, and the used ones alone
  are an address of the same document. A long address, such as a random one's 2,048 bits, mostly
  doesn't count.
- Every point of the final interval decodes to the same tokens, so the interval decides it exactly.
  Cells of longer prefixes nest, so the shortest that fits has a closed form: on a common scale, the
  bits that can go below the cell reach no higher than the top bit where the address differs from
  each bound, or than the bound's trailing zeros (ones, for the top).
- The numerics don't change, so `v1-rc2` opens `v1-rc1`'s addresses as the same documents.

**Rejected:**
- **The characters the decoder read:** the interval's precision grows 32 bits at a time, so it
  moves in jumps of about 6 characters, and counts characters that can change without changing the
  document.
- **Estimated in the app from the shortest address's length:** without the interval's bounds it
  can mark a character that matters as unused.
- **Characters from the engine:** ties the API to how the address is shown; bits give characters
  with one rounding, and also serve a bit-level view.
- **A binary search on the length:** about 10 comparisons of the bounds where the closed form needs
  one.
- **Shown only on `dev` until `v1`, the app checking whether the engine has it:** the deployed site
  and the previews run a candidate, so the feature couldn't be tried where it's used.
