# 0003. Find encodes the standard tokenization

Status: accepted · Topic: library · Supersedes: — · Superseded by: —

**Decision:** find tokenizes the text the standard way (as HF `tokenizers` does), appends
end-of-text unless the text reaches the cap, and encodes that.

**Why:**
- The same text can be reached through other token splits, so it has several addresses, and the
  standard split's may not be the shortest. Searching splits for the shortest isn't worth it for v1.
- The standard split is what a reference implementation can check.
