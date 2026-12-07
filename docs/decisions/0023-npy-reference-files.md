# 0023. `.npy` reference files

Status: accepted · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the llama.cpp reference dumps are `.npy` files, read by the CLI's own reader, which
checks every length.

**Why:**
- numpy writes and reads it, any tool can look inside, and a bad file is an error rather than a
  panic.

**Rejected:**
- **Our own binary formats** (the spike's `LKLOG`/`LKTOK`: a magic, counts, then raw arrays, parsed
  by hand with no bounds checks).
