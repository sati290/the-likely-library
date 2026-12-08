# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

For anything that crosses components, read [docs/spec/overview.md](docs/spec/overview.md) first.

## Docs rules

- Each docs folder's `README.md` is its index: one line per file saying when to read it. Open the index before reading further.
- Update docs in the same PR as the change they describe.
- One home for each fact, so link instead of repeating:
  - how things work, built and planned: [docs/spec/](docs/spec/README.md)
  - why, and what was rejected: [docs/decisions/](docs/decisions/README.md)
  - status and what's next: [docs/ROADMAP.md](docs/ROADMAP.md)
  - the UI spec: [docs/ui/](docs/ui/README.md)
  - measurements and finished work: [docs/records/](docs/records/README.md)
  - commands: the `README.md` next to the code they run.
- A decision gets a new ADR in `docs/decisions/`, copied from [TEMPLATE.md](docs/decisions/TEMPLATE.md) and added to the index. Don't rewrite an accepted ADR; supersede it with a new one. A rejected idea with no ADR of its own goes under the closest ADR's **Rejected** list.
- Specs describe what is built and what is planned, with no rationale. A section not built yet starts with `Status: planned (Phase N)`; when it's built, drop the marker and make the text match the code.
- Update `docs/spec/overview.md` when a component or a contract between components is added, removed or rewired.
- When a phase is finished, move its checklist from `docs/ROADMAP.md` to `docs/records/phases.md`.
- Every docs file starts with a one- or two-line header and is listed, with when to read it, in its folder's `README.md`. Keep files under about 200 lines (raw data in `docs/records/` excepted) and headings stable.
- Cross-reference with links (`[spec/engine.md#kv-cache](…)`), not prose. Code comments cite paths like `docs/spec/engine.md#kv-cache`.
- Run `python tools/check_docs.py` before pushing docs changes; CI runs it too.

## Git

- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
