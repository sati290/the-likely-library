# Task: docs restructure, spec out, task files in

Status: planned · Phase: none (docs) · Roadmap: [ROADMAP.md](../ROADMAP.md#outside-the-phases)

## What

The docs as [0040](../decisions/0040-docs-code-adrs-tasks.md) describes them:

- `docs/spec/` gone. Its facts live in the code's comments, the README next to the code, an ADR,
  or (for the components and contracts map) `docs/architecture.md`.
- No proposed ADRs: each became part of a task file, or was split so its built part is accepted.
- Every open roadmap item a task file; `ROADMAP.md` only the phases, their gates, and one line per
  task with a short description and a link.
- `engine/CLAUDE.md` indexing the rules a change must keep, each linking its ADR.
- `tools/check_docs.py` checking it all, with nothing left citing `docs/spec/`.

## Why

[0040](../decisions/0040-docs-code-adrs-tasks.md): its decision is in effect from the PR that adds
it; this task brings the files in line.

## How

**Order:** tasks first, so no plan is lost when the spec goes; then move the built facts; then
delete. One PR per step is fine; `check_docs.py` must pass after each.

### 1. Plans into task files

Every open roadmap item (Phases 2 to 10, and the open questions) becomes a task file, from
[TEMPLATE.md](TEMPLATE.md), with what the roadmap says about it. Items that only make sense
together may share a file (say, Phase 8's checks). The roadmap keeps one line per task.

Each planned spec section and proposed ADR goes, as notes, into the task that builds it. The ADR
file is deleted and its index row dropped (its number stays unused).

| Planned spec sections | Proposed ADRs | Into the task for (phase) |
|---|---|---|
| hosting.md#cloudflare-worker | 0027 | the Worker and R2 route (2.5) |
| engine.md#memory | 0026 | memory (3) |
| engine.md#worker, the `likely-wasm` row of engine.md#crates | — | the worker; the WASM API (3) |
| hosting.md#front-end | 0030 | the app scaffold (4) |
| library.md#pages-and-navigation | 0004, 0005 | pages and URL (4); prefetch (5) |
| editions.md#editions-in-links | 0012's freeze and fallback half | the URL's edition and fallback (6) |
| library.md#rolling-context, engine.md#rolling-kv-cache | 0032 | rolling KV cache (10) |

**Split, not moved:** 0011 and 0012 are half built. Each is superseded by a new, accepted ADR that
states only what's in effect: 0011's engine side (coder, `exp`, quantization and tokenizer in
Rust), 0012's definition of an edition (what it pins; page size free; the dev record). The
superseded proposed files are deleted rather than kept, since they were never accepted; the new
ADRs say what they replace. The rest goes to `bare-app.md` (0011's app side) and
`edition-freeze.md` (0012's freeze and links).

- [ ] A task file for every open roadmap item; `ROADMAP.md` down to one line per task.
- [ ] The two splits.
- [ ] The eight proposed ADRs deleted, the index updated.

### 2. Built facts next to the code

For each spec file, every fact goes to exactly one place; what only repeats the code or an ADR is
dropped.

| Spec | Where its facts go |
|---|---|
| overview.md | `docs/architecture.md`: components, contracts, flows, invariants, the diagram; links to code and ADRs instead of specs |
| coder.md | rustdoc on `coder.rs` (procedure, constants, the `Math.round` ties trap); address text in `codec.rs` |
| editions.md | determinism rules: `engine/CLAUDE.md` (rules index) and ADRs 0009–0011, 0037; what an edition is: the new 0012 split; where editions live: 0013 and `tools/README.md` |
| library.md | built parts (address, find, URL format) as rustdoc where built; the rest is planned (step 1) |
| model.md | GGUF and tokenizer: rustdoc on `gguf.rs`, `tokenizer.rs`; weights pipeline: `tools/README.md` and the comments in `editions/dev.toml` |
| engine.md | crates and layout: `engine/README.md`; forward pass, kernels and operation order, KV cache, API: rustdoc on the modules |
| validation.md | tools and reference files: `engine/README.md`, `tools/README.md`; test inventory: the tests' own module docs |
| hosting.md | R2: `tools/README.md` (`cloudflare.py`, `weights.py`); the rest is planned (step 1) |

- [ ] `docs/architecture.md`, listed in `CLAUDE.md`; `CLAUDE.md`'s pointer to `overview.md` moved
  to it.
- [ ] `engine/CLAUDE.md`: one line per rule (fixed order, no FMA or relaxed SIMD, no libm on the
  coding path, one thread, batching per row only, no `unsafe`, no numerics in TypeScript), each
  linking its ADR.
- [ ] Each spec file's facts moved as above.
- [ ] **Decide first** on the operation order (`engine.md#kernels-and-operation-order`): it is the
  most detailed part of the edition and the hardest to read back out of SIMD code. Rustdoc on
  `kernels.rs` is the default; check it reads as well there before deleting the spec.

### 3. Links, then delete

57 citations of `docs/spec/…` in code and CI, plus links from `CLAUDE.md`, `engine/README.md`,
`tools/README.md`, `ROADMAP.md`, five ADRs and five records (`grep -rn "spec/"` lists them).

- [ ] Code and CI comments cite the file or ADR that now holds the fact
  (`docs/decisions/0009-fixed-operation-order.md`, `engine/README.md#…`, or the module by path).
- [ ] Accepted ADRs and records: a link to the new home where there is one; otherwise a permalink
  to the spec at the last commit before its removal (accepted ADRs may take this small correction
  in place before `v1`; records already say their references are to the docs as they were then).
- [ ] `docs/spec/` deleted.
- [ ] `tools/check_docs.py` and `tools/README.md#check_docspy-links-and-indexes`: no spec left to
  special-case; `docs/records/tasks/` gets its `README.md` index with the first archived task.

## Done when

`python tools/check_docs.py` passes; `grep -rn "docs/spec\|spec/" --exclude-dir=.git` finds only
permalinks in ADRs and records; no ADR is `proposed`; every roadmap item is a task file.

- [ ] `ROADMAP.md` updated, and this file moved to `docs/records/tasks/` with a closing line: done
  (date), in which PRs, which ADRs it added (the two splits).
