# Tools

Each script's docstring says what it does and how; here, what to run, what it needs and what to
commit after.

## `weights.py`: an edition's weights

The weights aren't in git: `editions/<edition>.toml` pins them, and `weights.py` builds and checks
them in the git-ignored `.cache/`. Needs git, [uv](https://docs.astral.sh/uv/) and a C/C++
compiler (on Windows, Visual Studio with the C++ workload; no special shell). Run it with any
Python: it syncs `tools/.venv` and reruns itself there.

```sh
python tools/weights.py build                       # everything in the dev edition, lazily
python tools/weights.py build SmolLM2-360M-Q4_0     # one GGUF, with its inputs
python tools/weights.py build --edition v1          # another edition
python tools/weights.py fetch                       # the sources only
python tools/weights.py check                       # re-hash everything
python tools/weights.py build --force NAME          # rebuild even if up to date
python tools/weights.py compare A.gguf B.gguf       # per-tensor hashes and metadata
```

A GGUF whose hash isn't in the record yet is reported with its hash: add it to the record.

## `engine.py`: the engine's browser build

Needs the pinned Rust toolchain, the wasm-bindgen CLI at the version in `engine/Cargo.lock`
(`cargo install wasm-bindgen-cli --locked --version <that>`; the script checks), and `npm ci` in
`app/`.

```sh
python tools/engine.py build
```

It sets `VITE_DEV_ENGINE_HASH` in `app/.env.local` and puts the build into the app's local R2
([app/README.md](../app/README.md#the-local-r2)). Commit the `app/src/engine/likely_wasm.d.ts` it
writes. Any edition but `dev` gets its build from `edition.py cut`.

## `edition.py`: cutting an edition

Write `editions/<edition>.toml` by hand first (sources, llama.cpp, commands, GGUFs; exactly one
published), with no `[engine]` table, and commit it to `origin/main`. Its `[selftest]` comes from the
release CLI (`cargo build --release` in `engine/`) on the published GGUF: `likely encode <gguf>
"<SAMPLE>"` gives the address, and `likely decode <gguf> <address>` the fingerprint, `SAMPLE` being
the app's (`app/src/app.ts`). Then, from that clean commit:

```sh
python tools/edition.py cut v1-rc1 --update-env     # build, pin the engine, upload; name it in app/.env.deploy
python tools/edition.py cut v1-rc1 --local-only     # stop before R2, to try it in `npm run preview`
python tools/edition.py local dev                   # the dev GGUF into the app's local R2
```

Commit the record and `app/.env.deploy`. Needs what `weights.py` and `engine.py` need, and R2's
keys as for [upload](#r2-weightspy-upload-and-download). A rerun is safe.

## `measure.py`: comparing the candidates (Phase 0.5)

```sh
python tools/measure.py                             # everything: report.md and samples.md
python tools/measure.py ppl SmolLM2-360M-Q4_0       # one GGUF's bits per token
python tools/measure.py ppl --ctx 512 2048          # also at other contexts (f16 KV)
python tools/measure.py samples                     # random documents, to read
python tools/measure.py documents                   # whole random documents: length, end, cost
```

Settings and corpus: `tools/measure.toml`. A full report takes a few hours on a desktop CPU.
Comparing contexts is rough: [model-choice.md](../docs/research/model-choice.md#bits-per-token-by-context).

## `reference.py`: llama.cpp reference dumps for the engine (Phase 1)

```sh
python tools/reference.py tokens                    # each slice's tokens
python tools/reference.py logits                    # llama.cpp's logits, Q8_0 and F32
python tools/reference.py trace                     # token 0 through llama.cpp and `likely trace`
python tools/reference.py tiny                      # the tiny model's golden logits, into engine/testdata/
```

`trace` needs the release `likely` binary (`cargo build --release` in `engine/`).

## `unicode_tables.py` and `tokenizer_vectors.py`: the tokenizer (Phase 2)

```sh
python tools/unicode_tables.py                      # engine/likely-engine/src/tokenizer/unicode.rs
python tools/tokenizer_vectors.py                   # engine/likely-engine/tests/tokenizer_vectors.txt
```

`tokenizer_vectors.py` needs the venv, the 135M source and its Q8_0 GGUF. Commit both outputs.

## `tiny.py`: the tiny test model

```sh
python tools/tiny.py                                # engine/testdata/tiny.gguf, the same bytes each run
```

After changing it, rerun `reference.py tiny` and update the golden fingerprint in
`engine/likely-engine/tests/tiny.rs`.

## `coder-vectors.js`: test vectors for the coder (Phase 2)

Needs [Deno](https://deno.com). Rerun it only to add cases; commit the vectors.

```sh
deno run --allow-read --allow-write tools/coder-vectors.js
```

## `cloudflare.py`: the R2 buckets

Run by hand, once before the first upload ([0028](../docs/decisions/0028-cloudflare-py.md)):

```sh
npx wrangler login            # once
python tools/cloudflare.py
```

Put the r2.dev URL it prints in `.env` as `LIKELY_R2_URL` (below).

## R2: `weights.py upload` and `download`

```sh
python tools/weights.py upload                      # dev only, after `build` and `fetch`
python tools/weights.py download                    # the published GGUFs, into .cache/weights/
```

Any other edition is uploaded whole by `edition.py cut`. R2's addresses and keys aren't in the
repo ([0029](../docs/decisions/0029-r2-url-out-of-repo.md)): they come from the environment or a
git-ignored `.env` at the root:

```sh
LIKELY_R2_URL=https://pub-….r2.dev          # download: the public bucket, as cloudflare.py prints it
CLOUDFLARE_ACCOUNT_ID=…                      # upload: the S3 endpoint
R2_ACCESS_KEY_ID=…                           # upload: an R2 API token, made in the dashboard,
R2_SECRET_ACCESS_KEY=…                       #   Object Read & Write on both buckets
```

## `check_docs.py`: links and indexes

Checks the docs rules in [CLAUDE.md](../CLAUDE.md) that a script can. Any Python 3, from anywhere:

```sh
python tools/check_docs.py
```

## The Python environment

`tools/` is a uv project; `weights.py` syncs it, or by hand `uv sync --project tools`. When an
edition moves to a new llama.cpp, compare the converter's pins in `pyproject.toml` with that
llama.cpp's `requirements/requirements-convert_hf_to_gguf.txt`, then `uv lock`.
