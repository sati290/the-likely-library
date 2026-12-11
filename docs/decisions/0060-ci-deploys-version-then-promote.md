# 0060. CI deploys from main: a version, the smoke test on its preview URL, then the deploy

Status: accepted (2026-12-11) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** a workflow deploys the site on every push to main that changes `app/`, `editions/`
or the workflow, and by hand from the Actions tab. It builds, uploads a Worker version without
deploying it (`cf workers versions create --prebuilt`), runs `npm run e2e:deployed` on that
version's preview URL, and only if that passes deploys the version (`cf workers deployments
create`). Deploys run one at a time, in order, none cancelled. The Cloudflare API token, scoped to
Workers Scripts: Edit on this account only, is the `CLOUDFLARE_API_TOKEN` secret of a GitHub
environment, `production`, that only main can deploy to; the account ID and `LIKELY_SITE_URL` are
variables of that environment, not secrets ([0029](0029-r2-url-out-of-repo.md)).

**Why:**
- Only `app/` and `editions/` change what the site serves: the engine reaches it only through a cut
  edition, whose record is in `editions/` and whose name is in `app/.env.deploy`
  ([0053](0053-one-command-cuts-an-edition.md)). Docs and engine merges deploy nothing.
- Tested before it's live: a version that fails the smoke test never serves anyone, so there's no
  rollback to run, and no window with a broken site.
- An environment limited to main keeps the token from any workflow run on another branch; a
  repository secret is readable by them all. GitHub's deploy history comes with it.
- In order and never cancelled: two merges close together both deploy, the later one last.
- The pull request's checks already ran the tests; the deploy rebuilds only because the build is
  what it uploads.

**Rejected:**
- **Every merge to main:** redeploys an unchanged site on most merges.
- **By hand only, from the Actions tab:** a merge that's never deployed, until someone notices.
- **Deploying, then the smoke test, then rolling back on failure:** the broken version is live for
  minutes, and the rollback is one more step that can fail.
- **The token as a repository secret:** readable from any branch's workflows.
- **Cloudflare's Git-connected builds:** builds outside CI, apart from the checks and the smoke
  test, with a second place to keep the build's settings.
