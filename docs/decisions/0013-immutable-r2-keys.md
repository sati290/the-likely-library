# 0013. Immutable, hash-named, locked R2 keys

Status: accepted (2026-12-06) · Topic: editions · Supersedes: — · Superseded by: —

**Decision:** each edition's GGUF and engine `.wasm` sit in R2 under hash-named keys, apart from
app deploys, in buckets with an indefinite lock on the whole bucket.

**Why:**
- An app deploy can't change an edition's files.
- Immutable is enforced, not only a convention: the lock stops any object being overwritten or
  deleted, and hash-named keys mean a correct upload never overwrites.
- The cost: the dev edition's GGUFs stay forever too, one per rebuild that changes a hash, which is
  rare and cheap at R2's storage price.

**Rejected:**
- Locks on `editions/` and `sources/` prefixes (the first setup): redundant in buckets named for
  them.
