# 0048. Before `v1`, the deployed site runs `v1-rcN` editions; `dev` stays local

Status: accepted (2026-12-09); its upload by hand superseded by [0053](0053-one-command-cuts-an-edition.md) · Topic: editions · Supersedes: —

**Decision:** before `v1` is frozen, the deployed site runs a release-candidate edition,
`v1-rc1`, `v1-rc2`, …: a full edition with its own record and its own keys in R2
(`v1-rcN/<sha256>.gguf`, `.wasm`, `.js`). Its engine is a golden build uploaded by hand, as for any
frozen edition ([0047](0047-engine-wasm-and-glue-per-edition.md)). Any change to what the deployed
engine computes or exports, its numerics or its API, means a new N; a record never changes its
pinned hashes. The `dev` edition runs only locally (`npm run dev`, preview, the tests), and the
deployed site never serves it. `v1` is frozen from the last candidate, or after it if the numerics
had to change; an old candidate's links take the unsupported-edition fallback. Later editions
follow the same pattern (`v2-rc1`, …).

**Why:**
- The deployed site runs the engine the way `v1` will: from an edition record, a pinned golden
  build and R2. The record lookup, the edition in the URL and the fallback are tried on the real
  site before the freeze, not built at it.
- The bucket is locked ([0013](0013-immutable-r2-keys.md)), so whatever the deployed site runs stays
  forever. Candidates are cut only when a deploy needs a new engine, which is rare once the API is
  final; a dev build on every deploy would not be.
- It covers what freezing `v1` early would cover, without the risk: if the numerics never change,
  `v1` opens a candidate's addresses as the same pages; if they do, only links shared before launch
  are lost ([architecture.md#principles](../architecture.md#principles): no address is stable
  before `v1`).
- `v1-rcN` says what each one is (a candidate for `v1`), can't be confused with `dev`, and works
  the same way before any later edition. It counts from 1, as release candidates usually do.
- A whole edition per candidate, with the GGUF stored again under its prefix, keeps one rule
  for every key. The extra 145 MB per candidate costs almost nothing at R2's storage price.

**Rejected:**
- **The dev engine shipped with each app deploy as static assets, served at `/w/dev/`:** the deployed
  site would take a path no frozen edition uses, and `dev` links would break on every deploy.
- **A separate, unlocked bucket for dev:** another bucket, an upload with R2 credentials before
  every deploy, a cleanup rule, and a broken site when the upload is forgotten.
- **Dev engines uploaded by hand to the locked bucket:** every deployed build stays public forever
  under `dev/`, and the deploy depends on a manual step.
- **Freezing `v1` before the first deploy:** the full loop (find, the token limit) is what's most
  likely to show a numerics change, and that change has to come before the freeze.
- **Only `npm run preview` until the freeze:** drops the real hosting from the full-loop gate, and
  checks the deployed site across browsers only after the freeze.
- **The names `v0`, `d0`, `dev0` and `rc0`:** a deploy between two of them has no obvious next name,
  or the name reads as a snapshot of `dev`, or the scheme doesn't carry over to a later edition.
- **A candidate's record updated to a new build:** an edition's name would no longer mean one
  build, the rule `v1` depends on.
