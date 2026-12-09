# Briefs

One brief per roadmap phase, written in its planning session and deleted once the phase is
implemented. [roadmap.md](../roadmap.md) lists the phases and links each brief.

- **Plan:** copy [TEMPLATE.md](TEMPLATE.md) to `<phase>-<slug>.md`, check it against
  [architecture.md#principles](../architecture.md#principles) and the ADRs it touches, and link it
  from its phase in the roadmap. Choices still open go under **To decide**
  ([rules](../decisions/README.md#rules)).
- **Build:** each session starts at the brief, does a task and leaves the build green.
- **Finish:** move what lasts (tests, ADRs, contracts and rules into
  [architecture.md](../architecture.md), measurements into [research/](../research/README.md)), then
  delete the brief and reduce the phase to one line in the roadmap, in the same PR.
- **Abandon:** revert the work, or shrink the brief to what shipped and finish as above. Never leave
  half-built code without its brief.
