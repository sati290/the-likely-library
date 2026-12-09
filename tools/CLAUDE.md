# Tools

Commands: [README.md](README.md).

- `tools/` is a locked uv project: after changing `pyproject.toml`, run `uv lock` and commit `uv.lock` ([0018](../docs/decisions/0018-locked-env-and-downloads.md)).
- Builds are reproducible and pinned in `editions/<edition>.toml`: a new source, llama.cpp version or command goes there, never only in a script ([0015](../docs/decisions/0015-gguf-built-by-us.md)).
- R2 objects are immutable and locked; scripts never overwrite or delete them ([0013](../docs/decisions/0013-immutable-r2-keys.md)). Read `LIKELY_R2_URL` and keys from the environment or `.env`, never from the repo ([0029](../docs/decisions/0029-r2-url-out-of-repo.md)).
- `check_docs.py` uses the standard library only.
