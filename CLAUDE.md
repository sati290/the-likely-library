# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

## Docs rules

- One home for each fact, so link instead of repeating:
  - [docs/architecture.md](docs/architecture.md): principles every design must meet, system overview, component boundaries and contracts, determinism, editions. Lifetime: living. Mark what isn't built yet `Status: planned`, linked to the roadmap phase or brief that builds it. Only what must hold, a sentence or two each, linking the ADR for why; no commands, settings or CI.
  - [docs/roadmap.md](docs/roadmap.md): phases, their order and status. Lifetime: until the initiative ends.
  - `docs/roadmap/<phase>-<slug>.md`: a phase's brief (why, tasks, what's still to decide); start work there. Lifetime: until the phase is implemented ([workflow](docs/roadmap/README.md)).
  - [docs/decisions/](docs/decisions/README.md): why a choice was made, and what was rejected. Lifetime: permanent, superseded rather than edited. Check before choosing a library or pattern; propose a new ADR rather than contradicting one.
  - [docs/research/](docs/research/README.md): measurements behind decisions. Lifetime: while its decision stands. Read a study only when its decision is questioned.
  - the `README.md` next to the code ([engine/](engine/README.md), [tools/](tools/README.md), [app/](app/README.md)): what to run, what it needs, what to commit after. Not how the code works (its doc comments) or what CI runs (the workflow).
- Each docs folder's `README.md` holds its workflow and lists its files; the briefs are listed in `docs/roadmap.md`.
- Update docs in the same PR as the change they describe. Nothing is kept "for reference": git is the archive.
- What must hold on every change becomes a test or CI check; the docs give only the reason.
- Living and permanent docs never link the roadmap or a brief, which are temporary, except from a `Status: planned` marker. This index, the roadmap's own files and other temporary docs are exempt.
- A significant decision (a choice between real alternatives that others will build on) gets a new ADR ([how](docs/decisions/README.md#rules)).
- Keep files under about 200 lines (`docs/research/` excepted; `check_docs.py` sets tighter budgets) and headings stable. Over budget, cut detail rather than split. Code comments cite paths like `docs/architecture.md#determinism`. `python tools/check_docs.py` checks links and indexes.

## Git

- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
