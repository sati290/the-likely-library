# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

## Non-negotiables

- Never change the numerics casually: a different operation order re-addresses every document. Keep the [determinism rules](docs/architecture.md#determinism); an intended change updates the golden fingerprints in the same commit.
- No numerics outside the engine, none in TypeScript ([0011](docs/decisions/0011-no-numerics-in-typescript.md)).
- No `unsafe` and one thread in the engine ([0035](docs/decisions/0035-no-unsafe-engine.md), [0037](docs/decisions/0037-one-thread.md)); `#![forbid(unsafe_code)]` enforces the first.
- R2's URL and keys stay out of the repo ([0029](docs/decisions/0029-r2-url-out-of-repo.md)).

## Where things are

- [docs/architecture.md](docs/architecture.md): principles, the library, components, contracts, determinism, editions. Read it before anything that crosses components.
- [docs/roadmap.md](docs/roadmap.md): phases and status. Active work starts at `docs/specs/<id>/tasks.md` ([docs/specs/](docs/specs/README.md)).
- [docs/decisions/](docs/decisions/README.md): why, and what was rejected. Check before choosing a library or pattern; propose a new ADR rather than contradicting one.
- [docs/research/](docs/research/README.md): measurements behind decisions. Read a study only when its decision is questioned.
- [docs/ui/](docs/ui/README.md): the UI spec and the CSS/JS to reuse.
- Commands: the `README.md` next to the code ([engine/](engine/README.md), [tools/](tools/README.md)). How the code works: its own doc comments.

## Docs rules

- One home for each fact; link instead of repeating. Each docs folder's `README.md` is its index, one line per file.
- Update docs in the same PR as the change they describe. Nothing is kept "for reference": git is the archive.
- `docs/architecture.md` holds only what crosses components or must stay true: contracts, rules, the edition. Not built yet: mark it `Status: planned (Phase N)`.
- Work spanning several PRs gets a temporary folder in `docs/specs/`, deleted in the PR that finishes it, after its lasting content has moved to tests, ADRs, `architecture.md` or `research/` ([workflow](docs/specs/README.md#workflow)).
- A decision gets a new ADR from [TEMPLATE.md](docs/decisions/TEMPLATE.md), added to the index. Don't rewrite an accepted ADR; supersede it.
- Keep files under about 200 lines (raw data excepted) and headings stable. Code comments cite paths like `docs/architecture.md#determinism`. `python tools/check_docs.py` checks links and indexes.

## Git

- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
