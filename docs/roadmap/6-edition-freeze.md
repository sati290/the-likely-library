# Phase 6: edition freeze (`v1`)

## Why

An edition is frozen once its first address is shared
([architecture.md#principles](../architecture.md#principles)), so this is the last moment a change to
the numerics is free. After it, an engine change that alters any golden fingerprint is a new
edition.

## Tasks

- [ ] Lock the `v1` edition record ([architecture.md#editions](../architecture.md#editions)), with
  the 4,096 cap. The app shows the edition.
- [ ] Upload the edition's weights and engine `.wasm` to R2 under immutable, hash-named keys
  (`v1/…`, [0013](../decisions/0013-immutable-r2-keys.md)).
- [ ] The URL's edition goes from `dev` to `v1`, and the unsupported-edition fallback and warning
  go in.
- [ ] Publish the test vectors and the native CLI, so anyone can check an address offline. Its
  `decode` and `encode` take any GGUF today: they check its SHA-256 against the edition record
  (or say which edition it is), so a wrong file can't give a wrong document without a word.

## To decide

- **What defines an edition** (the plan so far): everything that changes a single logit or
  frequency; page size and UI don't, so they stay free to change.
- **Unsupported editions** (the plan so far): links carry the edition; an unsupported one opens the
  address in the current edition with a warning that the page differs from what was shared, and
  the URL switches to the current edition, so sharing it again is consistent. Old editions might
  be kept, no promises, so a link must still open something.
- Where the test vectors and the CLI are published (the repo's releases, R2, or both).
