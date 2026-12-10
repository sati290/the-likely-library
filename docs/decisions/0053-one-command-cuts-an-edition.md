# 0053. One command cuts an edition; the app bundles its record; `.env.deploy` names the deployed one

Status: accepted (2026-12-10) · Topic: editions · Supersedes: the upload by hand in [0047](0047-engine-wasm-and-glue-per-edition.md) and [0048](0048-deployed-site-on-v1-rc-editions.md)

**Decision:** an edition other than `dev` is made by one command, `tools/edition.py cut
<edition>`, from a record written by hand up to its engine. The command builds and checks the
weights, makes the golden engine build from a clean commit on main, appends that build's hash
and commit to the record as `[engine]`, puts everything into the app's local R2, and uploads it all to R2.
The app reads the record at build time: a Vite plugin bundles `editions/<edition>.toml` as
`virtual:edition`. `npm run deploy` builds in mode `deploy`, which takes the edition from
`VITE_EDITION` in the committed `app/.env.deploy`; `cut --update-env` sets it. Other modes serve
`dev` unless `VITE_EDITION` is set, and a deploy of `dev` fails the build.

**Why:**
- One command can't skip a step or run them out of order. The engine's hash can't be known until
  the build, so the command writes it into the record, as the weights pipeline's record is
  written once and then only checked.
- Pinning from a clean commit on main makes the recorded `commit` mean the code the build came
  from, and keeps it after a squash merge deletes the branch. `--force` exists for trying a cut:
  it marks the commit `-dirty` or with its branch (`-<branch>`), and such a build never leaves the local R2.
- A record that pins an engine never changes; CI checks it (`tools/check_editions.py`).
- A rerun is safe: a record that already pins an engine reuses that build and never rebuilds it
  ([0048](0048-deployed-site-on-v1-rc-editions.md): a pinned hash never changes), and keys already
  in R2 are checked, not uploaded again.
- The upload shares `weights.py`'s code, so the lock and hash checks are in one place for the
  GGUF and the engine alike.
- The app needs only the edition's name, engine hash and GGUF hash, all in the record in git.
  Bundling them needs no request at startup and no copy of the record in R2.
- A committed `.env.deploy` that Vite reads in one mode keeps `npm run dev`, preview and the tests
  on `dev` while `npm run deploy` can never ship `dev`.
- `smol-toml` parses the record in the plugin: small, no dependencies, TOML 1.0.

**Rejected:**
- **Separate commands (`weights.py upload`, an `engine.py upload`, a hand edit of the record):**
  steps that can be forgotten or done against the wrong build.
- **Fetching the record at runtime:** a request before anything else can start, and the record
  copied into R2 as well as git.
- **A Python step writing a JSON file for the app:** a generated file that goes stale between
  runs.
- **The deployed edition as a variable set at each deploy:** easy to forget, and nothing in git
  says what's deployed.
- **The newest record by name:** `v1-rc10` sorts before `v1-rc2`, and `v1` against `v1-rcN` is
  ambiguous.
- **Rewriting the record with a TOML writer:** loses its comments and layout; the command appends
  the `[engine]` table as text.
