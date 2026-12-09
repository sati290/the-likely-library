# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

For anything that crosses components, read [docs/spec/overview.md](docs/spec/overview.md) first (`docs/architecture.md` once [the docs restructure](docs/tasks/docs-restructure.md) is done).

## Docs rules

The layout and why: [0040](docs/decisions/0040-docs-code-adrs-tasks.md). Migration in progress
([tasks/docs-restructure.md](docs/tasks/docs-restructure.md)): until it's done, `docs/spec/` and
the proposed ADRs still exist. Read them, but add nothing new to them; new plans go in task files.

- Each docs folder's `README.md` is its index: one line per file saying when to read it. Open the index before reading further. `docs/tasks/`'s index is [ROADMAP.md](docs/ROADMAP.md).
- Update docs in the same PR as the change they describe.
- One home for each fact, so link instead of repeating:
  - how things work: the code, its comments, and the `README.md` next to it (commands too). The
    components and the contracts between them: `docs/architecture.md` (today [docs/spec/overview.md](docs/spec/overview.md)).
  - why, and what was rejected: [docs/decisions/](docs/decisions/README.md), only for decisions in effect.
  - status and what's next: [docs/ROADMAP.md](docs/ROADMAP.md), an index of phases and tasks.
  - a planned piece of work, its what, why and how: one file in [docs/tasks/](docs/tasks/TEMPLATE.md).
  - the UI spec: [docs/ui/](docs/ui/README.md)
  - measurements and finished work, archived tasks included: [docs/records/](docs/records/README.md)
- A roadmap item with open questions or design work gets a task file, copied from
  [docs/tasks/TEMPLATE.md](docs/tasks/TEMPLATE.md) and linked from the roadmap; a plain checkbox
  stays in `ROADMAP.md`.
- A decision is drafted in its task file, in the ADR template's shape. When it takes effect (built,
  or for a policy, adopted) it becomes a numbered ADR in `docs/decisions/`, copied from
  [TEMPLATE.md](docs/decisions/TEMPLATE.md) and added to the index. Don't rewrite an accepted ADR;
  supersede it with a new one. A rejected idea with no ADR of its own goes under the closest ADR's
  **Rejected** list.
- When a task is done: its decisions become ADRs, what's worth reading about how it works moves
  next to the code, and the file moves to `docs/records/tasks/` with a closing line (date, PR, ADRs).
- When a phase is finished, move its checklist from `docs/ROADMAP.md` to `docs/records/phases.md`.
- Update `docs/architecture.md` when a component or a contract between components is added, removed or rewired.
- Every docs file starts with a one- or two-line header and is listed, with when to read it, in its folder's index. Keep files under about 200 lines (raw data in `docs/records/` excepted) and headings stable.
- Cross-reference with links (`[decisions/0009-fixed-operation-order.md](…)`), not prose. Code comments cite paths like `docs/decisions/0009-fixed-operation-order.md` or another file by path.

## Git

- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
