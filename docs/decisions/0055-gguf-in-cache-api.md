# 0055. The GGUF kept in the Cache API, written while it loads

Status: accepted (2026-12-11) · Topic: hosting · Supersedes: —

**Decision:** the engine's Web Worker keeps each GGUF it downloads in the Cache API, in the store
`likely-gguf`, under its `/w/` path. A download goes to the loader and to the store at once; the
store keeps it only once it has ended. A load reads a kept copy instead of the network. A copy that
fails the load as `File` is deleted, so the retry downloads it again. Nothing is evicted by the app:
every edition's GGUF stays until the browser clears it. If the Cache API is refused or fails to
write (out of room, say), the load goes on without it.

**Why:**
- The GGUF is 145 MB: downloading it on every visit, reload and retry is the app's main cost to
  the reader. Browsers' HTTP caches don't promise to keep an entry that large, even with
  `immutable`; the Cache API keeps what it's given until the browser clears the origin's storage.
- Keys are hash-named and never change what they hold
  ([0013](0013-immutable-r2-keys.md)), so a kept copy never goes stale and needs no validation;
  the engine's SHA-256 check at load catches a corrupt one.
- Written while it loads: one read of the network, no wait for the copy before the load starts.
  The download is split by hand, not with `tee`, so a stopped load cancels it rather than
  finishing it for the store.
- Kept in the worker, behind the worker protocol's `Sources` (`fetch`, and `forget` for a file
  that failed as `File`): the protocol's messages don't change.
- Nothing evicted: editions change rarely, so old copies are few, and the browser already clears
  an origin's storage under pressure. Evicting would need the app to decide which GGUFs are still
  wanted, which a later site serving more than one edition would have to undo.

**Rejected:**
- **The HTTP cache alone:** may drop a 145 MB entry at any time.
- **OPFS or IndexedDB:** the file written and read back by our own code, for what the Cache API
  does with a `Response`.
- **Download into the store first, then load from it:** reads every byte twice and delays the
  load's start.
- **Keeping only the GGUF just loaded:** cleanup code for a few old copies the browser can clear
  on its own.
- **`navigator.storage.persist()`:** a permission prompt in some browsers, for an offline use that
  isn't planned yet.
