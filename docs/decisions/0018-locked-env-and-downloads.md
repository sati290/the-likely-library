# 0018. A locked uv environment and Xet downloads

Status: accepted · Topic: model · Supersedes: — · Superseded by: —

**Decision:** the tools' Python environment is a uv project locked in `tools/uv.lock`; sources are
downloaded with `huggingface_hub` and Xet at a fixed 8 connections.

**Why:**
- A locked environment gives every machine the same packages.
- Hugging Face's CDN sometimes throttled a single connection to ~35 KB/s, and Xet's adaptive
  concurrency then backed off to one connection (~34 KB/s); at a fixed 8 it held ~0.8 MB/s.

**Rejected:**
- **An unlocked venv** (`uv pip install` of llama.cpp's own requirements file): it pins torch and
  transformers but leaves numpy, sentencepiece, protobuf, CMake and Ninja as ranges, so two
  machines could get different packages (only the GGUF hashes would catch it, after the build).
  The locked project costs copying the converter's pins by hand when an edition moves to a new
  llama.cpp.
- **Our own parallel range downloader** (8 MB chunks over 8 connections, resumable): up to ~7 MB/s
  once, but timings varied too much between runs to show it beats Xet, and an off-the-shelf client
  is less code to keep. Eight fixed ranges, before that, stalled on one slow connection.
- **Caching file hashes** by size and modification time: an up-to-date build in 0.3 s instead of
  1.9 s (2.7 GB of GGUFs), not worth a state file and trusting timestamps over bytes.
