# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

How it works and why is in `docs/DESIGN.md`; the implementation plan is in `docs/ROADMAP.md`.

## Structure

- `docs/`: design notes and the UI spec (`design/`).
- `poc/`: the proof of concept in plain JS, kept runnable as a reference.
- `engine/`: the Rust engine, compiled natively and to WASM.
- `app/`: the TypeScript front end.
- `editions/`: edition records (weights sources, commands, hashes).
- `tools/`: development tools; see `tools/README.md`.
- `.cache/` (git-ignored): llama.cpp, downloaded sources and built GGUFs.

## Rules

- Keep `docs/DESIGN.md` and `docs/ROADMAP.md` up to date with every change; record failed or rejected ideas, and why, in `DESIGN.md`.
- Avoid repeating the same information in multiple documents.
- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
