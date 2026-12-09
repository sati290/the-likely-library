# 0040. Docs: code says how, ADRs say why, task files hold the plan

Status: accepted (2026-12-09) · Topic: docs · Supersedes: — · Superseded by: —

**Decision:** `docs/spec/` goes. How things work is told by the code, its comments and the README
next to it; why, by ADRs, which are only written once their decision is in effect; what's next, by
one file per task in `docs/tasks/`, every roadmap item one task, archived to `docs/records/tasks/`
when done. `ROADMAP.md` only lists the tasks, each with a short description. The migration:
[tasks/docs-restructure.md](../tasks/docs-restructure.md).

- **What an edition pins, the coder's shape, the determinism rules** are decisions, so ADRs
  (0006–0012, 0037). Their values (constants, hashes, fingerprints) live in the code,
  `editions/*.toml` and the test vectors.
- **ADR status** is `accepted` or `superseded`; `proposed` goes. An ADR is accepted when its
  decision takes effect: when it is built, or, for a policy with no code, when it is adopted. It is
  numbered then, so abandoned drafts leave no gaps.
- **A task file** ([tasks/TEMPLATE.md](../tasks/TEMPLATE.md)) is free-form: what, why and how,
  as far as they're known, with notes, options and open questions. It gets formal during
  implementation: the decisions it settles become numbered ADRs, what's worth reading about how it
  works goes next to the code, and the file is archived as a record of the work, not a description
  of the code.
- **The rules a change must keep** (numerics, threads, `unsafe`, TypeScript) are indexed in
  `engine/CLAUDE.md`, one line per rule linking its ADR, so they load when the engine is touched.
- **The components and contracts map** (today `spec/overview.md`) stays, alone, as
  `docs/architecture.md`: it describes no single piece of code.

**Why:**
- Most of `spec/` repeats the code (`engine.md`, `validation.md`, `hosting.md`, `model.md`) or the
  ADRs (`editions.md`, `coder.md` restate 0006–0012). Two copies drift; the code doesn't.
- The spec's `Status: planned` sections and the proposed ADRs are both plans, split across two
  places and the roadmap. A task file keeps a plan's what, why and how together until it's built.
- `ROADMAP.md` (234 lines) mixes the plan's overview with its details; open questions like the WASM
  API's are crammed into one bullet. With every item a task, the roadmap stays a short list and
  each item has room to grow.
- Plans change while they're built; a formal decision record before the code exists gets
  rewritten anyway. A loose task file costs nothing to change.
- A proposed ADR next to accepted ones reads as decided. With only accepted ADRs, `decisions/` is
  what the code follows, which matters most for what an edition freezes.

**Rejected:**
- Keeping a slim spec for the frozen contract (editions, coder, address): the parts that aren't
  values are decisions, already in ADRs; the values are in code and test vectors, which define them.
- The contract written as project rules only: rules suit constraints on how code is written, not
  what an edition is; `engine/CLAUDE.md` indexes the rules and links the ADRs instead.
- Proposed ADRs kept, accepted once built (the old rule): the plan's why then lives apart from its
  what and how, and the folder mixes decided and undecided.
- Task files only for items with open questions, small ones as roadmap checkboxes: two places for
  plans again, and a small item that grows has to move.
- Decisions drafted in the ADR template's shape inside the task: formal too early.

**Evidence:** —
