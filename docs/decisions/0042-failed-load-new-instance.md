# 0042. A failed load retries in a new WASM instance

Status: superseded by [0052](0052-only-find-slot-fallible.md) · Topic: engine · Supersedes: — · Superseded by: [0052](0052-only-find-slot-fallible.md)

**Decision:** when loading the model fails (a dropped download, a bad hash), the Web Worker drops
the WASM instance and instantiates a fresh one for the retry. An instance never loads twice.

**Why:**
- WASM memory never shrinks. The model frees its buffer when a load fails
  ([0040](0040-model-owns-its-file.md)), but the pages it grew stay, so a retry in place could
  need room for a second copy on top of them.
- A fresh instance starts from the same state as the first load, so the peak memory of a retry is
  the peak memory of any load ([0043](0043-memory-200-to-300-mb.md)).
- Instantiating again is cheap next to the 145 MB download: the compiled module is kept and only
  instantiated anew.

**Rejected:**
- **Retrying in the same instance:** relies on the allocator reusing the freed pages exactly,
  which nothing guarantees, and a failure halfway through could leave state the next load sees.
