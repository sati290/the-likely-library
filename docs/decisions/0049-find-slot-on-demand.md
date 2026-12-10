# 0049. Separate slots for open and find; find's made on first use

Status: accepted (2026-12-10) · Topic: engine · Supersedes: [0043](0043-memory-200-to-300-mb.md) · Superseded by: —

**Decision:** the app holds two KV slots: a `Decoder` for the open document and an `Encoder` for
find. The model and the decoder are allocated at load, with the GGUF download streamed into its
place. The encoder is made the first time the reader opens find, then kept for the session. Peak
memory stays between 200 and 300 MB and as close to the low end as the design allows, with no hard
cap: about 196 MB until the first find, and about 250 MB after it. If the device can't afford the
model and the decoder, the boot screen says so. If it can't afford find's slot, find says so and
the open document stays as it was.

**Why:**
- A find never costs the reader their place. With one shared slot, a find would reset the open
  document's KV cache, and every token after it would have to be decoded again from the start.
  Deep in a document that takes minutes ([0022](0022-thin-api-owned-slots.md) rejected the shared
  slot for the same reason).
- Find is expected to be rare. Making its slot on demand keeps the common case, reading, near the
  low end: 144.8 MB of weights plus 50.1 MB for the decoder's KV at the 4,096 cap, plus under 1 MB
  of scratch for one token.
- With find: another 50.1 MB of KV plus the encoder's batch of 16 (3.67 MB,
  [research/batched-prefill.md](../research/batched-prefill.md)), about 250 MB in all. That's still
  inside the range, and only for readers who use find.
- The engine API already gives each slot its own state ([0022](0022-thin-api-owned-slots.md)), so
  nothing in the engine changes.
- Allocating once still holds for what every reader uses. WASM memory never shrinks, so once find's
  slot is made it is kept rather than dropped: the reader's actions can grow memory at most once.
- The range is kept from 0043: 135M Q8_0 needs 194.9 MB before scratch, so a strict 200 MB cap is
  too tight, and a range lets a design choice cost a few MB without a new decision.

**Rejected:**
- **One slot, shared by open and find** (the decoder and encoder turned into each other over one
  state): a find restarts the open document from its first token.
- **Both slots at load:** every reader pays about 54 MB for a feature few of them use.
- **Dropping find's slot after each find:** the memory stays allocated anyway, and nothing
  guarantees the allocator puts the next slot in the same pages.
- **A strict 200 MB cap** (from 0043): too tight for 194.9 MB of fixed cost.
- **Holding the GGUF whole in a JS buffer first** (from 0043): another 145 MB at load.
- **Caching other documents' decoder state** (from 0043): a full KV slot each for little gain. The
  retrieved text, which is tiny, is kept instead.
