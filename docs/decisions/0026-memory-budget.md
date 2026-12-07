# 0026. A 200 MB budget, one KV slot, allocated once

Status: proposed · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** peak memory is at most 200 MB (weights, one KV slot at the full cap, scratch),
allocated once at load. Context and memory are decided by peak memory, not deep-page speed.

**Why:**
- Deep pages may be slow; the reader decides whether to keep pressing NEXT.
- WASM memory never shrinks, so a fixed pool makes peak memory independent of what the reader
  does, and a device that can't afford it fails on the boot screen, not mid-document.
- 135M Q8_0 takes 194.9 MB before scratch, leaving ~5 MB, enough for a one-token step.
- Holding the GGUF whole in a JS buffer first would add 145 MB at load, so it streams into place.

**Rejected:**
- **Caching other documents' decoder state:** a full KV each for little gain. Retrieved text
  (tiny) is kept instead.

Open: whether a find may run while a document stays open (a second slot, about 245 MB), decided
with the app in Phase 4.
