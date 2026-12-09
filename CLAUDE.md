# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

## Docs rules

- One home for each fact, so link instead of repeating:
  - [docs/architecture.md](docs/architecture.md): principles every design must meet, system overview, component boundaries and contracts, determinism, editions. Lifetime: living. Mark what isn't built yet `Status: planned`, linked to the roadmap phase or spec that builds it.
  - [docs/roadmap.md](docs/roadmap.md): phases, their order and status. Lifetime: until the project ends.
  - [docs/specs/](docs/specs/README.md): the work in progress, one folder each; start at its `tasks.md`. Lifetime: until the work ships.
  - [docs/decisions/](docs/decisions/README.md): why a choice was made, and what was rejected. Lifetime: permanent, superseded rather than edited. Check before choosing a library or pattern; propose a new ADR rather than contradicting one.
  - [docs/research/](docs/research/README.md): measurements behind decisions. Lifetime: while its decision stands. Read a study only when its decision is questioned.
  - [docs/ui/](docs/ui/README.md): the UI spec and the CSS/JS to reuse. Lifetime: living.
  - the `README.md` next to the code ([engine/](engine/README.md), [tools/](tools/README.md)): commands. Lifetime: living. How the code works: its own doc comments.
- Each docs folder's `README.md` is its index, one line per file.
- Update docs in the same PR as the change they describe. Nothing is kept "for reference": git is the archive.
- Work in progress gets a temporary folder in `docs/specs/`, deleted in the PR that finishes it, after its lasting content has moved to tests, ADRs, `architecture.md` or `research/` ([workflow](docs/specs/README.md#workflow)).
- A decision gets a new ADR from [TEMPLATE.md](docs/decisions/TEMPLATE.md), added to the index. Don't rewrite an accepted ADR; supersede it.
- Keep files under about 200 lines (`docs/research/` excepted) and headings stable. Code comments cite paths like `docs/architecture.md#determinism`. `python tools/check_docs.py` checks links and indexes.

## Git

- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
