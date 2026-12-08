# 0029. R2's URL and keys kept out of the repo

Status: accepted (2026-12-06) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** the tools read `LIKELY_R2_URL` and the upload keys from the environment or a
git-ignored `.env`; CI gets the URL as a repository variable (not a secret).

**Why:**
- The keys are secrets.
- The r2.dev URL isn't secret (anyone downloading sees it), but it's deployment-specific: the repo
  says what the files are (the edition record's hashes), not where one deployment keeps them.
- The custom domain is different: it's the site itself, and goes in `wrangler.jsonc`.

**Rejected:**
- The URL in the edition record or `tools/README.md`: public, and it would outlive the switch to the
  custom domain in the record's history.
- `.cache/`: a cache, wiped freely.
