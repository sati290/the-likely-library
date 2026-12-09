# Phase 10: rolling context (after launch)

## Why

Documents that reach the 4,096 cap continue instead of stopping, and find takes texts of any
length. Moved here from Phase 1b, since it keeps `v1`'s pages: a document's first 4,096 tokens
don't change, so every `v1` address shows the same pages.

## Tasks

- [ ] Build the rolling KV cache with an attention sink, and the sink re-rotation with our own
  `sin`/`cos`. The engine's numerics up to the cap stay exactly `v1`'s. → An ADR for the design.
- [ ] **Measure:** perplexity on long texts at W = 4,096 vs full context (texts up to 8,192 tokens,
  the trained context), and ms/token at steady state (for information, not a gate).
- [ ] **Check compatibility:** `v1`'s test vectors and fingerprints still pass, and a document's
  first 4,096 tokens match `v1`'s.
- [ ] **Edition:** W and the sink rule join it (see To decide). → The case in
  [architecture.md#editions](../architecture.md#editions), an ADR.
- [ ] **App:** the `limit` state goes; page labels without a total; tests past W on the tiny test
  model; `reference.html` and `ui/README.md` updated.

## To decide

- **The design** (the plan so far): a rolling KV cache of the first token (an attention sink) plus
  the last W = 4,096 tokens, evicting the oldest window entry each step with no recomputation, so
  cost per token stays at the cost at context W and memory is fixed.
  - RoPE: window keys keep their absolute positions; sink keys are stored unrotated and rotated
    each step as if just before the window. Positions grow without bound, so `sin`/`cos` are
    computed per position with our own f64 functions, not a table.
  - Rejected: re-reading the last W tokens every step (W model steps per token); sliding in jumps,
    re-reading W tokens as one batched prefill every so often (quality dips after each jump).
- **The edition, before building:** rolling context inside `v1`, or a new edition that declares
  `v1` compatible (no warning, URL kept).

## Notes

- A found text that reaches the cap, which `v1` encodes without end-of-text, decodes to that text
  plus a continuation, and finding it again gives a new address.
- No token cap: documents run until end-of-text or until the reader stops pressing NEXT; pages show
  no total, and find takes texts of any length. Deep links, if Phase 9 adds them, stop at the old
  cap (page 1,000 would mean about 1¾ hours of decoding).
