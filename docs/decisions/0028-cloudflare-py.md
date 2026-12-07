# 0028. `cloudflare.py` for the buckets

Status: accepted (2026-12-06) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** Cloudflare is set up from the repo by the smallest means: the Worker, its binding,
headers and domain in `wrangler.jsonc`; the two R2 buckets by `tools/cloudflare.py`, run by hand,
every step idempotent, standard library only, using wrangler's login. Uploading objects belongs to
`weights.py`, since the edition record already says what should exist.

**Why:**
- The planned setup is one DNS zone, two R2 buckets and one Worker, and it isn't expected to change.
- wrangler's config can't express r2.dev access or locks.
- wrangler's login means no token to create and store by hand.

**Rejected:**
- **OpenTofu / Terraform** (Cloudflare provider v5): a new binary and a state file for about five
  resources, and a bootstrap problem (state kept in R2 needs a bucket created by hand first). The
  Worker would still be best left to wrangler, so two places would describe the setup. Worth
  reconsidering if it grows (more DNS, WAF rules, several zones).
- **Our own check/apply tool** (desired state in a TOML, a diff against the live settings): its one
  gain is noticing dashboard changes, which running the setup again resets anyway.
- **Pulumi and Alchemy:** as OpenTofu, with a heavier engine or a younger tool.
- **wrangler's commands for the buckets:** wrangler only arrives with the Worker, and
  `r2 bucket create` fails on an existing bucket, so idempotence would mean parsing its errors.
