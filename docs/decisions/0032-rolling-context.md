# 0032. Rolling context: a rolling KV cache with one attention sink

Status: proposed · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** documents continue past 4,096 tokens with a rolling KV cache of the first token
(an attention sink) plus the last W = 4,096 tokens, evicting the oldest window entry each step.

**Why:**
- Lifts the link between context and document length while staying deterministic: the window
  rule is part of the edition.
- Compatible with `v1`: a document's first 4,096 tokens don't change, so it can come after
  launch. Before launch it would only have added engine and UI work.
- Positions grow without bound, so a precomputed `sin`/`cos` table can't cover them: they are
  computed per position, with our own f64 functions so their bits are fixed.
- Flat speed and fixed memory: cost per token stays at the cost at context W, with no
  recomputation.

**Rejected:**
- Re-reading the last W tokens every step: W model steps per token.
- Sliding in jumps (re-reading W tokens every so often, as one batched prefill each time):
  quality dips after each jump.

**Evidence:** none yet; Phase 10 measures perplexity at W = 4,096 against full context.
