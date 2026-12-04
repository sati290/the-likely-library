# Tools

## `weights.py`: an edition's weights

The weights aren't in git. `editions/<edition>.toml` records where they come from (Hugging Face
repos at pinned commits, with SHA-256s), the pinned llama.cpp, the commands that make each GGUF,
and the GGUFs' SHA-256s. `weights.py` downloads, builds and checks against it, in the git-ignored
`.cache/`.

### One-time setup: llama.cpp at the pinned tag

The tag and commit are in the edition record (`[llama_cpp]`). Needs git, [uv](https://docs.astral.sh/uv/),
and a C/C++ compiler (on Windows: Visual Studio's MSVC; CMake and Ninja come from the venv).

```sh
git clone --depth 1 --branch v1.1.1 https://github.com/ggml-org/llama.cpp .cache/llama.cpp
uv venv .cache/venv
VIRTUAL_ENV=.cache/venv uv pip install -r .cache/llama.cpp/requirements/requirements-convert_hf_to_gguf.txt ./.cache/llama.cpp/gguf-py cmake ninja
```

Then build, with the venv's `Scripts` (Windows) or `bin` on `PATH`. On Windows, in a Developer
shell for x64 (`VsDevCmd.bat -arch=x64`):

```sh
cmake -S .cache/llama.cpp -B .cache/llama.cpp/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_SERVER=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_APP=OFF
cmake --build .cache/llama.cpp/build --target llama-quantize llama-perplexity llama-completion
```

`llama-perplexity` and `llama-completion` are for Phase 0.5's measurements; the GGUFs only need
`llama-quantize`.

### Use

```sh
python tools/weights.py fetch     # sources into .cache/hf/, hashes checked
python tools/weights.py build     # GGUFs into .cache/weights/, hashes checked
python tools/weights.py check     # re-hash everything
python tools/weights.py build --force SmolLM2-135M-Q8_0   # rebuild one
.cache/venv/Scripts/python tools/weights.py compare A.gguf B.gguf   # tensor-by-tensor
```

A file whose hash isn't in the record yet is reported with its hash, to be added to the record.
