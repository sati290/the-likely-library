# Briefs

How a phase's brief is written, worked from and finished.

- **Plan:** copy [TEMPLATE.md](TEMPLATE.md) to `<phase>-<slug>.md`, check it against
  [architecture.md#principles](../architecture.md#principles) and the ADRs it touches, link it from
  its phase in the roadmap, and point the phase's `Status: planned` links in
  [architecture.md](../architecture.md) at it. Choices still open go under **To decide**
  ([rules](../decisions/README.md#rules)). A significant choice gets its ADR when it's made, in the
  PR that makes it; the brief's tasks link it.
- **Build:** each session starts at the brief, does a task and leaves the build green. In the same
  PR, what the task settled goes where it lasts: contracts and rules into
  [architecture.md](../architecture.md) with their `Status: planned` markers dropped, a significant
  choice made along the way into a new ADR; then the task is ticked and its **To decide** entries
  leave the brief.
- **Finish:** once the last task is done, delete the brief and reduce the phase to one line in the
  roadmap, in the same PR.
- **Abandon:** revert the work, or shrink the brief to what shipped and finish as above. Never leave
  half-built code without its brief.
