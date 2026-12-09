# 0040. Docs: code says how, ADRs say why, task files hold the plan

Status: accepted (2026-12-09) · Topic: docs · Supersedes: — · Superseded by: —

**Decision:** `docs/spec/` goes. How things work is told by the code, its comments and the README
next to it; why, by ADRs, which are only written once their decision is in effect; what's next, by
one file per task in `docs/tasks/`, indexed by `ROADMAP.md` and archived to `docs/records/tasks/`
when done. The migration: [tasks/docs-restructure.md](../tasks/docs-restructure.md).

- **What an edition pins, the coder's shape, the determinism rules** are decisions, so ADRs
  (0006–0012, 0037). Their values (constants, hashes, fingerprints) live in the code,
  `editions/*.toml` and the test vectors.
- **ADR status** is `accepted` or `superseded`; `proposed` goes. An ADR is accepted when its
  decision takes effect: when it is built, or, for a policy with no code, when it is adopted. It is
  numbered then, so abandoned drafts leave no gaps.
- **A task file** (from [tasks/TEMPLATE.md](../tasks/TEMPLATE.md)) says what, why and how, and
  when it's done. Its decisions are drafted inside it in the ADR template's shape; finishing the
  task copies each out as a numbered ADR, moves anything still worth reading next to the code, and
  archives the file as a record of the work, not a description of the code.
- **Not every roadmap item gets a file:** one with open questions or design work does; a plain
  checkbox stays in `ROADMAP.md`.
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
  API's are crammed into one bullet.
- A proposed ADR next to accepted ones reads as decided. With only accepted ADRs, `decisions/` is
  what the code follows, which matters most for what an edition freezes.

**Rejected:**
- Keeping a slim spec for the frozen contract (editions, coder, address): the parts that aren't
  values are decisions, already in ADRs; the values are in code and test vectors, which define them.
- The contract written as project rules only: rules suit constraints on how code is written, not
  what an edition is; `engine/CLAUDE.md` indexes the rules and links the ADRs instead.
- Proposed ADRs kept, accepted once built (the old rule): the plan's why then lives apart from its
  what and how, and the folder mixes decided and undecided.
- One file per roadmap checkbox: dozens of files with one line each.

**Evidence:** —
