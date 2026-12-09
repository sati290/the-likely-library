# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

## Docs rules

- One home for each fact, so link instead of repeating:
  - principles, the library, components, contracts, determinism, editions: [docs/architecture.md](docs/architecture.md). Read it before anything that crosses components.
  - phases and status: [docs/roadmap.md](docs/roadmap.md)
  - the work in progress: [docs/specs/](docs/specs/README.md). Start at its `tasks.md`.
  - why, and what was rejected: [docs/decisions/](docs/decisions/README.md). Check before choosing a library or pattern; propose a new ADR rather than contradicting one.
  - measurements behind decisions: [docs/research/](docs/research/README.md). Read a study only when its decision is questioned.
  - the UI spec and the CSS/JS to reuse: [docs/ui/](docs/ui/README.md)
  - commands: the `README.md` next to the code ([engine/](engine/README.md), [tools/](tools/README.md)). How the code works: its own doc comments.
- Each docs folder's `README.md` is its index, one line per file.
- Update docs in the same PR as the change they describe. Nothing is kept "for reference": git is the archive.
- `docs/architecture.md` holds only what crosses components or must stay true: contracts, rules, the edition. Not built yet: mark it `Status: planned (Phase N)`.
- Work in progress gets a temporary folder in `docs/specs/`, deleted in the PR that finishes it, after its lasting content has moved to tests, ADRs, `architecture.md` or `research/` ([workflow](docs/specs/README.md#workflow)).
- A decision gets a new ADR from [TEMPLATE.md](docs/decisions/TEMPLATE.md), added to the index. Don't rewrite an accepted ADR; supersede it.
- Keep files under about 200 lines (raw data excepted) and headings stable. Code comments cite paths like `docs/architecture.md#determinism`. `python tools/check_docs.py` checks links and indexes.

## Git

- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
