# Rolling context

The parked design for the optional Phase 10 ([ROADMAP.md](../ROADMAP.md)), moved as is from the design notes that
preceded [spec/](../spec/README.md). Section references in it are to those notes' old sections.

Lifts the link between context and document length: keep decoding past 4,096 tokens with a
fixed-size context. Deterministic as long as the window rule is part of the edition.
**Compatible with `v1`:** a document's first 4,096 tokens don't change, so every `v1` address
shows the same pages, and so it can come after launch (deferred from Phase 1b: before
launch it would only have added engine and UI work). Two differences, both at the cap: a
document that ran to the cap continues past it; and a found text that reaches the cap, which
`v1` encodes without end-of-text, decodes to that text plus a continuation, while finding it
again appends end-of-text and gives a new address. Texts below the cap find the same address.
**Open until then:** whether rolling context ships inside `v1` or as a new edition that declares
`v1` compatible (no "page differs" warning, the URL kept); the edition rules (Determinism and
editions) have no such case yet.

- **Rolling KV cache with one attention sink** (StreamingLLM style): keep the first token (token 0
  at position 0, a natural sink) plus the last W tokens, W + 1 entries in all, and evict the
  oldest window entry each step with no recomputation. Cost per token stays at the cost at
  context W: flat speed, fixed memory. A document is unchanged until its context passes W + 1
  entries.
- **RoPE:** window keys keep their absolute positions (rotated once; only distances matter). Sink
  keys are stored unrotated and rotated each step as if just before the window, so their distance
  never exceeds W. Positions grow without bound, so `sin`/`cos` are our own (f64, fixed range
  reduction) rather than a table.
- **W = 4,096,** set by memory.
- **No token cap:** documents run until end-of-text or until the reader stops pressing NEXT. Pages
  show no total (`PAGE 12`, not `12/16`), and the `limit` state goes away. Find uses the same window
  rule, so texts of any length can be found.
- **Deep links, if Phase 9 adds them, stop at the old cap:** page 1,000 would mean about 1¾ hours
  of decoding.
- **Rejected:** re-reading the last W tokens every step (W model steps per token); sliding in jumps
  (re-reading W tokens every so often, as one batched prefill each time: quality dips after each
  jump).
