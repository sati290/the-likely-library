# Tools

## `weights.py`: an edition's weights

The weights aren't in git. `editions/<edition>.toml` records where they come from (Hugging Face
repos at pinned commits, with SHA-256s), the pinned llama.cpp, the commands that make each GGUF,
and the GGUFs' SHA-256s. `weights.py` builds and checks against it, in the git-ignored `.cache/`.

Needs git, [uv](https://docs.astral.sh/uv/) and a C/C++ compiler. On Windows that's Visual
Studio with the C++ workload: the script finds it with `vswhere` and builds inside its developer
environment, so no special shell is needed.

```sh
python tools/weights.py build                       # everything in the dev edition
python tools/weights.py build SmolLM2-360M-Q4_0     # one GGUF, with its inputs
python tools/weights.py build --edition v1          # another edition
```

Run it with any Python: it first syncs `tools/.venv` (step 2 below) and reruns itself there.

`build` is lazy. It works out which GGUFs are missing, don't match their pinned hash, or have an
input being rebuilt, and only then sets up what those need, each step skipped when it's already
done:

1. llama.cpp cloned at the record's tag, checked against its commit (`.cache/llama.cpp/`).
2. `tools/.venv`, synced with `uv sync --locked` to `tools/uv.lock` (see below).
3. llama.cpp's tools: `llama-quantize` for the GGUFs, plus `llama-perplexity` and the shared
   `llama` library for `measure.py` (`.cache/llama.cpp/build/bin/`).
4. The sources, downloaded with `huggingface_hub` (Xet, 8 parallel connections) at the pinned
   commit and hash-checked (`.cache/hf/`).
5. The GGUFs, each checked against its pinned hash (`.cache/weights/`).

Step 3 is stamped with the llama.cpp commit (`.cache/stamps/`), so moving the record to a new
llama.cpp rebuilds the tools. Every run re-hashes the files it checks, so an up-to-date build takes
about 2 s for the dev edition.

Other commands:

```sh
python tools/weights.py fetch                       # the sources only
python tools/weights.py check                       # re-hash everything
python tools/weights.py build --force NAME          # rebuild even if up to date
python tools/weights.py compare A.gguf B.gguf       # per-tensor hashes and metadata values (gguf-py's gguf_hash, gguf_dump)
```

A GGUF whose hash isn't in the record yet is reported with its hash, to be added to the record.

## `engine.py`: the engine's browser build

Builds the dev edition's engine for the browser: `likely-wasm`, run through the wasm-bindgen CLI. The
`.wasm` and its JS glue are one build, both named by the `.wasm`'s SHA-256, as R2 serves them
([0047](../docs/decisions/0047-engine-wasm-and-glue-per-edition.md)). Needs the pinned Rust
toolchain, the wasm-bindgen CLI at the version in `engine/Cargo.lock` (the script checks:
`cargo install wasm-bindgen-cli --locked --version <that>`), and `npm ci` in `app/`. Otherwise
standard library only.

```sh
python tools/engine.py build
```

It writes `.cache/engine/dev/<sha256>.wasm` and `.js`, sets `VITE_DEV_ENGINE_HASH=<sha256>` in
`app/.env.local` (git-ignored; other lines are kept), and writes the generated types to
`app/src/engine/likely_wasm.d.ts` (committed; CI checks it matches a fresh build). It then puts both
files into the app's local R2 ([app/README.md](../app/README.md#the-local-r2)). The dev edition's
hash isn't pinned anywhere: every engine change gives a new one. Any other edition's golden build
is made by `edition.py cut` (below).

## `edition.py`: cutting an edition

Makes an edition other than `dev` in one command, from its record
([0053](../docs/decisions/0053-one-command-cuts-an-edition.md)). Write `editions/<edition>.toml` by
hand first (llama.cpp, commands, sources, GGUFs; exactly one published), with no `[engine]` table,
and commit it. Then, from that clean commit:

```sh
python tools/edition.py cut v1-rc1 --update-env
```

It builds and checks the published GGUF (as `weights.py build`), makes the golden engine build into `.cache/engine/<edition>/` (as `engine.py build`), appends its hash and
commit to the record as `[engine]`, puts the GGUF and engine into the app's local R2, and uploads
the GGUF, its license, its source (fetched first) and the engine to R2 (as `weights.py upload`, below).
`--update-env` then sets `VITE_EDITION` in `app/.env.deploy`, the edition `npm run deploy` serves.
Commit the record and `.env.deploy`.

- `--local-only` stops before R2: the edition runs in `npm run preview` (built with
  `VITE_EDITION=<edition> npm run build`) without anything public. It refuses `--update-env`: a deploy would serve an
  edition that isn't in R2.
- The engine is built from a clean commit on `origin/main`, so the recorded commit outlives the
  branch. `--force` builds it anyway, recording the commit as `<sha>-dirty` or `<sha>-<branch>`;
  only with `--local-only`, since such a build never goes into R2, whose keys are locked.
- Once a record pins an engine it never changes: `python tools/check_editions.py <base>` fails if
  one pinned in `<base>` differs (CI runs it against the pull request's base).
- A rerun is safe: a record that pins an engine reuses that build from `.cache/engine/` (it fails
  if the build isn't there; it's never rebuilt), and keys already in R2 are only checked.

Needs what `weights.py` and `engine.py` need, and R2's keys as for `upload`.

`python tools/edition.py local dev` puts the dev edition's published GGUF into the app's local R2,
downloaded first as `weights.py download` does, for `npm run dev:engine` (with `engine.py build`).
Standard library only, and `LIKELY_R2_URL` when it downloads.

## `measure.py`: comparing the candidates (Phase 0.5)

Runs an edition's GGUFs (default: all of them) through the pinned llama.cpp and prints a table:
bits per token on each corpus slice, per KV cache type, bits per random document, and memory.

```sh
python tools/measure.py                             # everything: report.md and samples.md
python tools/measure.py ppl SmolLM2-360M-Q4_0       # one GGUF's bits per token
python tools/measure.py ppl --ctx 512 2048         # also at other contexts (f16 KV)
python tools/measure.py samples                     # random documents, to read
python tools/measure.py documents                   # whole random documents: length, end, cost
```

`tools/measure.toml` holds the settings and the corpus: three slices (`wiki`, `fiction`, `code`),
each file pinned by an immutable URL and its SHA-256, downloaded once into `.cache/corpus/`.

- **Bits per token** is log₂ of `llama-perplexity`'s final estimate, at context 4,096 with flash
  attention, once with an f16 KV cache and once with Q8_0 (the F32 references: f16 only). With
  `--ctx`, at other contexts as well (f16 only): at context c, scored tokens see c/2 to c−1
  tokens. The report then adds a table of bits per token by context. **Comparing contexts is
  rough**, unlike comparing GGUFs at one context, which score the same tokens:
  - Each context scores different text. llama-perplexity cuts a slice into whole chunks of c
    tokens, drops the remainder and scores the second half of each chunk, so every context
    scores a different half of the corpus and drops a different tail (`code`: 124 chunks at 512,
    7 at 8,192).
  - A slice is several documents joined end to end, so a long context often reaches back into an
    unrelated document, which a library document never does.

  Large steps between contexts are real; differences of a few hundredths of a bit per token are
  within these effects ([model-choice.md](../docs/research/model-choice.md#bits-per-token-by-context)). Cost by position from
  token 0, within each document, would need a measurement of its own.
- **Samples** start from token 0, as every document does, and draw at temperature 1 with nothing
  else (no top-k, top-p or penalties). `llama-completion` can't do that (it stops at once on a
  prompt that ends in end-of-text), so `measure.py` calls the pinned build's `llama.dll` through
  ctypes and samples in its own code; the struct layouts in it follow that commit's `llama.h`.
- **Documents** (`documents`) are the same, run to the 4,096-token cap: how often a random
  document ends on its own, how long it runs, and what it costs per token.

Every run is kept in `.cache/measure/` under the GGUF's hash and a key over the rest of what
decides it: the llama.cpp commit, plus llama-perplexity's settings and the slice's text, or the
sampler's version (`SAMPLER` in `measure.py`, to bump when sampling changes). A finished run isn't
run again; a changed one is. A full report takes a few hours on a desktop CPU, nearly all of it the Q8_0-KV runs
(llama.cpp's CPU flash attention is ~4× slower with a quantized cache).

## `reference.py`: llama.cpp reference dumps for the engine (Phase 1)

What the engine is checked against ([architecture.md#validation](../docs/architecture.md#validation)), from the same pinned
`llama.dll` that `measure.py` drives, into `.cache/reference/`:

```sh
python tools/reference.py tokens                    # each slice's tokens, as llama-perplexity sees them
python tools/reference.py logits                    # llama.cpp's logits, 512 tokens per slice, Q8_0 and F32
python tools/reference.py trace                     # token 0 through llama.cpp and `likely trace`
python tools/reference.py tiny                      # the tiny test model's golden logits, into engine/testdata/
```

The files are `.npy` (layouts: `reference.py`'s docstring). Then, from `engine/` after
`cargo build --release`: `likely logits GGUF X.logits.npy...`, `likely compare A.logits.npy
B.logits.npy` and `likely ppl GGUF SLICE.tokens.npy` (`likely --help`).

llama.cpp rotates Q, K and V by a Hadamard matrix before a quantized KV cache; the engine doesn't,
so the dumps run with it off (`LLAMA_ATTN_ROT_DISABLE=1`, set in the environment of a second
process, since llama.dll's C runtime doesn't see later `os.environ` changes). `--rot` leaves it on,
into files tagged `.rot`. `trace` needs the release `likely` binary and prints, tensor by tensor,
how far the two runs are apart, up to the first Q8_0 rounding that differs.

## `unicode_tables.py` and `tokenizer_vectors.py`: the tokenizer (Phase 2)

```sh
python tools/unicode_tables.py                      # engine/likely-engine/src/tokenizer/unicode.rs
python tools/tokenizer_vectors.py                   # engine/likely-engine/tests/tokenizer_vectors.txt
```

`unicode_tables.py` needs no venv; it downloads the pinned UCD files into `.cache/ucd/`.
`tokenizer_vectors.py` needs the venv, the 135M source and its Q8_0 GGUF. Both outputs are
committed; what they hold: [0017](../docs/decisions/0017-own-tokenizer.md).

## `tiny.py`: the tiny test model

Writes `engine/testdata/tiny.gguf`, the engine's test model (its shape: `tiny.py`'s docstring), with gguf-py from `tools/.venv` (the version the pinned llama.cpp
has), and prints its SHA-256. Random weights from Python's `random.Random` with a fixed seed, whose
stream Python keeps stable, so a rerun writes the same bytes: `git status` shows no change. After
changing it, rerun `reference.py tiny` and update the golden fingerprint in
`engine/likely-engine/tests/tiny.rs`.

```sh
python tools/tiny.py
```

## `coder-vectors.js`: test vectors for the coder (Phase 2)

Runs `poc/coder.js`, the coder's independent oracle, on a synthetic model and writes
`engine/likely-engine/tests/coder-vectors.json`, which `cargo test` checks the engine's coder
against ([architecture.md#validation](../docs/architecture.md#validation)). Needs [Deno](https://deno.com):

```sh
deno run --allow-read --allow-write tools/coder-vectors.js
```

The vectors are committed; rerun it only to add cases.

## `cloudflare.py`: the R2 buckets

Sets up the two buckets: `likely-editions`, public on its r2.dev URL, and `likely-sources`, the
private archive of the source safetensors. Each gets an indefinite lock on all of it, so nothing
in it can be overwritten or deleted. Every step is
idempotent, so it's safe to run again; it resets any setting changed in the dashboard. Run it by
hand, once before the first upload. Why a script: [0028](../docs/decisions/0028-cloudflare-py.md).

```sh
npx wrangler login            # once
python tools/cloudflare.py
```

Access comes from wrangler's login, read with `wrangler auth token` (wrangler 4, from December
2025; installed globally, or found by `npx` where it's installed), or from `CLOUDFLARE_API_TOKEN`
if set (an account token with Workers R2 Storage: Edit). The account is `CLOUDFLARE_ACCOUNT_ID`,
or the only one the login can see. Otherwise standard library only, so any Python 3.11+ runs it.
It prints the public bucket's r2.dev URL: put it in `.env` as `LIKELY_R2_URL` (below).

## R2: `weights.py upload` and `download`

`upload` takes only `dev`; any other edition goes up whole, engine included, with `edition.py cut`,
which runs this same upload. The GGUFs marked `publish = true` in the edition record go to `likely-editions` as
`<edition>/<sha256>.gguf`, with their source's license as `<sha256>.LICENSE`; every file of that
source goes to the private `likely-sources` as `<sha256>`. Each object's metadata says what it is
to someone who finds it by its hash alone: its name, SHA-256, license, where it comes from (the
Hugging Face repo and commit) and the edition record; a download gets its name back from
`Content-Disposition`. Keys already there are skipped, after checking the recorded SHA-256; the
locks mean metadata can't be changed afterwards, so a difference is only reported.

```sh
python tools/weights.py upload                      # after `build` and `fetch`
python tools/weights.py download                    # the published GGUFs, into .cache/weights/
```

`download` needs only the standard library (no venv) and checks each file against the record.

R2's addresses and keys aren't in the repo (why: [0029](../docs/decisions/0029-r2-url-out-of-repo.md)). They come from
the environment or from a git-ignored `.env` at the root, `KEY=value` lines, the environment
winning:

```sh
LIKELY_R2_URL=https://pub-….r2.dev          # download: the public bucket, as cloudflare.py prints it
CLOUDFLARE_ACCOUNT_ID=…                      # upload: the S3 endpoint
R2_ACCESS_KEY_ID=…                           # upload: an R2 API token,
R2_SECRET_ACCESS_KEY=…                       #   Object Read & Write on the two buckets
```

The token is made by hand in the dashboard (R2 → Manage API tokens → Object Read & Write, applied
to `likely-editions` and `likely-sources`); the locks stop it overwriting or deleting anything. CI gets `LIKELY_R2_URL` as a repository variable.

## `check_docs.py`: links and indexes

Checks the rules in [CLAUDE.md](../CLAUDE.md) that a script can: every relative Markdown link and
`#anchor` resolves, every `docs/…md#anchor` cited in code or config resolves, no lasting doc links the roadmap except
from a `Status: planned` marker, and every file under
`docs/` is listed in its folder's `README.md` (`CLAUDE.md` for `docs/` itself, `docs/roadmap.md`
for the briefs in `docs/roadmap/`). Standard library
only; run it from anywhere, with any Python 3:

```sh
python tools/check_docs.py
```

It prints one line per problem and exits 1 if there are any. CI runs it on every pull request
(`.github/workflows/docs.yml`), and a Claude Code Stop hook (`.claude/hooks/check_docs.py`) runs it
at the end of each turn when `docs/` differs from `origin/main`, sending any problems back to Claude.

## The Python environment

`tools/` is a uv project (`pyproject.toml`, `uv.lock`, `.python-version`): llama.cpp's converter
dependencies, `gguf` for `compare`, and CMake and Ninja, all locked. `weights.py` syncs it before
use; by hand, `uv sync --project tools`.

The converter's pins are copied from the pinned llama.cpp's
`requirements/requirements-convert_hf_to_gguf.txt`. When an edition moves to a new llama.cpp,
compare them again, update `pyproject.toml` and run `uv lock`.
