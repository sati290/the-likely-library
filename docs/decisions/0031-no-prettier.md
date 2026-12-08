# 0031. No Prettier for now

Status: accepted (2026-12-05) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** no formatter over the repo's non-Rust files for now; Rust stays under `cargo fmt`,
checked in CI.

**Why:**
- Built and tested, then dropped: a root `package.json`, a pinned Node, a CI job and two hooks are a
  lot of tooling for a repo that is mostly Rust and prose, and every edit would risk formatting
  diffs that cost review time and tokens.
- Worth another look once `app/` has enough TypeScript to need a formatter; `deno fmt` was the
  alternative considered then.

**Rejected:**
- **Prettier over the whole repo** (JS, HTML, CSS, JSON, YAML and Markdown, checked in CI, with
  hooks to format before a push).
