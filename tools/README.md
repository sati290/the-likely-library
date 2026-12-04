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

`build` is lazy. It works out which GGUFs are missing, don't match their pinned hash, or have an
input being rebuilt, and only then sets up what those need, each step skipped when it's already
done:

1. llama.cpp cloned at the record's tag, checked against its commit (`.cache/llama.cpp/`).
2. A venv with the converter's requirements from that checkout, its `gguf-py`, CMake and Ninja
   (`.cache/venv/`).
3. llama.cpp's tools: `llama-quantize` for the GGUFs, plus `llama-perplexity` and
   `llama-completion` for Phase 0.5 (`.cache/llama.cpp/build/bin/`).
4. The sources, downloaded in parallel resumable chunks and hash-checked (`.cache/hf/`).
5. The GGUFs, each checked against its pinned hash (`.cache/weights/`).

Steps 2 and 3 are stamped with the llama.cpp commit (`.cache/stamps/`), so moving the record to a
new llama.cpp redoes them. Every run re-hashes the files it checks, so an up-to-date build takes
about 2 s for the dev edition.

Other commands:

```sh
python tools/weights.py fetch                       # the sources only
python tools/weights.py check                       # re-hash everything
python tools/weights.py build --force NAME          # rebuild even if up to date
python tools/weights.py compare A.gguf B.gguf       # tensor by tensor (runs in the venv)
```

A GGUF whose hash isn't in the record yet is reported with its hash, to be added to the record.
