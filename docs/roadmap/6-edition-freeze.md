# Phase 6: edition freeze (`v1`)

## Why

An edition is frozen once its first address is shared
([architecture.md#principles](../architecture.md#principles)), so this is the last moment a change to
the numerics is free. After it, an engine change that alters any golden fingerprint is a new
edition.

## Tasks

- [x] Write the `v1` record ([architecture.md#editions](../architecture.md#editions)): `v1-rc2`'s
  weights and the 4,096 cap. `cut` writes the self-test's golden values, which the app checks
  ([0066](../decisions/0066-self-test-golden-values-in-the-record.md)).
- [ ] Cut `v1` (`tools/edition.py cut v1`, [0053](../decisions/0053-one-command-cuts-an-edition.md))
  from main: a fresh golden build, its hash compared with `v1-rc2`'s (the engine hasn't changed
  since), and its golden values, into R2 under `v1/…` ([0013](../decisions/0013-immutable-r2-keys.md)).
- [ ] The deployed site on `v1` (`app/.env.deploy`), its preview passing the golden values on the
  real model; tag `v1` at the commit its engine is built from.
