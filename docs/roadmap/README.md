# Briefs

How a phase's brief is written, worked from and finished. [roadmap.md](../roadmap.md) is the index
of the briefs.

- **Plan:** copy [TEMPLATE.md](TEMPLATE.md) to `<phase>-<slug>.md`, check it against
  [architecture.md#principles](../architecture.md#principles) and the ADRs it touches, link it from
  its phase in the roadmap, and point the phase's `Status: planned` links in
  [architecture.md](../architecture.md) at it. Choices still open go under **To decide**
  ([rules](../decisions/README.md#rules)).
- **Build:** each session starts at the brief, does a task and leaves the build green.
- **Finish:** move what lasts (tests, ADRs, contracts and rules into
  [architecture.md](../architecture.md) with their `Status: planned` markers dropped, measurements
  into [research/](../research/README.md)), then delete the brief and reduce the phase to one line in
  the roadmap, in the same PR.
- **Abandon:** revert the work, or shrink the brief to what shipped and finish as above. Never leave
  half-built code without its brief.
