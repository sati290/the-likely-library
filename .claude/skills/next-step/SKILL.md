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
6. If the PR runs the `preview` workflow (it touches `app/` or `editions/`), wait for its `preview` check to finish (GitHub sets the URL only then), and take the URL from the newest `preview` deployment of the branch: `gh api "repos/{owner}/{repo}/deployments?environment=preview&ref=<branch>&per_page=1"`, then the `environment_url` of its latest status (`.../deployments/<id>/statuses`).
7. Write the summary for the user, with the preview's URL if there is one, then always watch the PR's checks. If one fails, fix it, push, and watch again.
