# Specs

Temporary specs for work in progress: one folder per roadmap phase (or a feature within one) that
spans more than one PR. Work that fits in one PR needs no folder; its PR description is its spec.
No folder is active right now.

## Workflow

1. **Start.** Create `docs/specs/<phase>-<slug>/` from the templates below, check the design against
   [architecture.md#principles](../architecture.md#principles) and the ADRs it touches, and link the
   folder from its phase in [roadmap.md](../roadmap.md).
2. **Build.** Each session starts at `tasks.md`, does a task and leaves the build green. A change of
   intent goes into `spec.md` first, then into the tasks. A choice worth keeping gets an ADR,
   `proposed` until built.
3. **Finish.** The last task moves what lasts: acceptance criteria become tests, ADRs are accepted,
   new contracts or rules go into [architecture.md](../architecture.md), measurements behind a
   decision go into [research/](../research/README.md), and agent rules go into a `CLAUDE.md`. Then
   delete the folder in the same PR and mark the phase done in the roadmap.
4. **Abandon.** Revert the work, or shrink the spec to what shipped and finish as above. Never leave
   code without its spec.

## `spec.md` template

```markdown
# <Phase or feature>: spec

Roadmap: <link>. Relies on: <ADRs>. Creates: <draft ADRs>.

## What and why
## Acceptance criteria
- AC-1: …
## Design
How it is built; contracts it adds or changes.
## Open questions
```

## `tasks.md` template

```markdown
# <Phase or feature>: tasks

Spec: ./spec.md

- [ ] 1. … (AC-1)  <- next
- [ ] n. Finish: distill into lasting docs and tests; delete this folder

## Notes
Progress and decisions a checkbox can't carry, newest last.
```
