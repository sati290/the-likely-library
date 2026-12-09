# Specs

Temporary specs for work in progress: one folder per roadmap phase or feature, deleted when it
ships. No folder is active right now.

## Workflow

1. **Plan.** Create `docs/specs/<phase>-<slug>/` with `spec.md` and `tasks.md`, copied from
   [TEMPLATE-spec.md](TEMPLATE-spec.md) and [TEMPLATE-tasks.md](TEMPLATE-tasks.md); check the design against
   [architecture.md#principles](../architecture.md#principles) and the ADRs it touches, link the
   folder from its phase in [roadmap.md](../roadmap.md), and point the phase's `Status: planned`
   links in [architecture.md](../architecture.md) at the spec.
2. **Build.** Each session starts at `tasks.md`, does a task and leaves the build green. A change of
   intent goes into `spec.md` first, then into the tasks. A choice still open sits under **To decide** in `spec.md`; once
   it is built, it becomes an accepted ADR.
3. **Finish.** The last task moves what lasts: acceptance criteria become tests, the choices made become ADRs,
   new contracts or rules go into [architecture.md](../architecture.md) (its `Status: planned` markers
   dropped), measurements behind a
   decision go into [research/](../research/README.md), and agent rules go into a `CLAUDE.md`. Then
   delete the folder in the same PR and mark the phase done in the roadmap.
4. **Abandon.** Revert the work, or shrink the spec to what shipped and finish as above. Never leave
   code without its spec.
