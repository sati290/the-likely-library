# The Likely Library

A library of every possible text, where an address is an arithmetic-coded point and its length follows a language model's probabilities.

How it works and why is split by topic (`DESIGN.md` plus the `DESIGN-*.md` topic files); read only the file the work touches, and `grep` for a section rather than reading a whole file:

- `docs/DESIGN.md`: the idea, the mapping (addresses), the coder, determinism and editions.
- `docs/DESIGN-MODEL.md`: model, tokenizer, weights, quantization, how GGUFs are built (`tools/weights.py`, `editions/`).
- `docs/DESIGN-ENGINE.md`: engine decisions (why our own, API, worker protocol, the memory budget) and what was rejected.
- `docs/DESIGN-APP.md`: the screen, pages and navigation, rolling context, stack and hosting.
- `docs/DESIGN-POC.md`: the proof of concept: lessons, baseline measurements, rejected experiments.
- `docs/ENGINE.md`: the engine's implementation reference: how it computes (kernels, operation order, layouts, validation).
- `docs/MODEL-CHOICE.md`, `docs/ENGINE-SPIKE.md`: the measurements behind past decisions.
- `docs/ROADMAP.md`: the implementation plan.

## Structure

- `docs/`: design notes and the UI spec (`design/`).
- `poc/`: the proof of concept in plain JS, kept runnable as a reference.
- `engine/`: the Rust engine, compiled natively and to WASM.
- `app/`: the TypeScript front end.
- `editions/`: edition records (weights sources, commands, hashes).
- `tools/`: development tools; see `tools/README.md`.
- `.cache/` (git-ignored): llama.cpp, downloaded sources and built GGUFs.

## Rules

- Keep the design notes (the topic file a change touches) and `docs/ROADMAP.md` up to date with every change; record failed or rejected ideas, and why, in that topic file, next to the decision.
- Avoid repeating the same information in multiple documents.
- Work on a feature branch by default, new branches should always start from a fresh main unless asked otherwise.
- When on a feature branch you can commit and push without asking for permission.
- Branches are squash merged through PRs.
