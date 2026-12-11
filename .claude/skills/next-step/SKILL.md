---
name: next-step
description: Plan and build the next roadmap step, then simplify, review and open a PR.
disable-model-invocation: true
---

1. Read `docs/roadmap.md` and the brief of the next unfinished step.
2. Present a plan, listing every decision it needs (from the brief's **To decide** and any new ones). Stop and wait.
3. Implement only once the plan is explicitly approved.
4. When done, run `/simplify`, then `/code-review high --fix --include-nits`.
5. Push once at the end, then open a PR.
6. Write the summary for the user, then always watch the PR's checks. If one fails, fix it, push, and watch again.
