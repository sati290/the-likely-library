# Phase 6: edition freeze (`v1`)

## Why

An edition is frozen once its first address is shared
([architecture.md#principles](../architecture.md#principles)), so this is the last moment a change to
the numerics is free. After it, an engine change that alters any golden fingerprint is a new
edition.

## Tasks

- [ ] Lock the `v1` edition record ([architecture.md#editions](../architecture.md#editions)), with
  the 4,096 cap. The app shows the edition.
- [ ] Cut `v1` (`tools/edition.py cut v1`, [0053](../decisions/0053-one-command-cuts-an-edition.md)):
  weights and a golden engine build, its hash pinned in the record
  ([0047](../decisions/0047-engine-wasm-and-glue-per-edition.md)), in R2 under immutable,
  hash-named keys (`v1/…`, [0013](../decisions/0013-immutable-r2-keys.md)). If the numerics
  didn't change since the last `v1-rcN`, its build ([0048](../decisions/0048-deployed-site-on-v1-rc-editions.md);
  see To decide).
- [ ] The deployed site's edition goes from `v1-rcN` to `v1`, and the unsupported-edition fallback
  goes in, so the candidates' links still open: home's edition warning
  ([ui/](../ui/README.md#states)) moves above the page opened, reworded.
- [ ] Publish the test vectors and the native CLI, so anyone can check an address offline.

## To decide

- **What defines an edition** (the plan so far): everything that changes a single logit or
  frequency; page size and UI don't, so they stay free to change.
- **Unsupported editions** (the plan so far): links carry the edition; an unsupported one opens the
  address in the current edition with a warning that the page differs from what was shared, and
  the URL switches to the current edition, so sharing it again is consistent. Old editions might
  be kept, no promises, so a link must still open something.
- Where the test vectors and the CLI are published (the repo's releases, R2, or both).
- **The self-test's golden values:** record `v1`'s self-test address and fingerprint in its record,
  and have the app check them rather than only print the fingerprint
  ([0060](../decisions/0060-self-test-in-the-open-documents-decoder.md)).
- **The last candidate's engine as `v1`'s:** `cut` makes a new golden build, whose hash differs
  from the candidate's unless the build is byte for byte the same. Taking the candidate's pinned build instead needs `cut` to
  be told where it comes from (say, `--engine-from v1-rcN`), or `v1` gets a new build checked
  against the candidate's golden fingerprints.
