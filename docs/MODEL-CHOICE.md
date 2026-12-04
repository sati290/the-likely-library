# Model and quantization: the measurements

Phase 0.5's comparison of the candidate GGUFs (ROADMAP.md, *0.5*). The decision and its reasons
are in [DESIGN.md](DESIGN.md), *Model and weights*; this file holds the numbers behind it and how
they were made.

## How

`python tools/measure.py` (tools/README.md), edition `dev`, llama.cpp `v1.1.1` built by
`weights.py`. Every GGUF is ours (`editions/dev.toml`): same recipe, so the candidates differ
only in model and type.

- **Bits per token** = log₂ of `llama-perplexity`'s final PPL estimate: the average address length
  per token, the library's own measure. Context 4,096, the library's; llama-perplexity scores the
  second half of each chunk, so every scored token has 2,048–4,095 tokens of context (a document's
  early tokens, with less context, cost somewhat more). The chunks don't start with token 0
  (SmolLM2's GGUF has `add_bos_token = false`), unlike a document. Flash attention on for every
  run, so the two KV types differ only in the cache.
- **Corpus** (`tools/measure.toml`, every file pinned by commit and SHA-256), three slices:
  - `wiki`: wikitext-2-raw's test split (llama.cpp's usual perplexity text), 1.29 M characters.
  - `fiction`: *Pride and Prejudice* and *The Adventures of Sherlock Holmes* (Project Gutenberg,
    hard-wrapped lines), 1.25 M characters.
  - `code`: CPython 3.13.0's `Lib/argparse.py` and `Objects/listobject.c`, 0.23 M characters.

  Probably all in SmolLM2's training data: good for ranking the candidates against each other, not
  as an absolute score.
- **Samples:** random documents from token 0, temperature 1 with no other sampler (what decoding
  random bits gives), Q8_0 KV, first 256 tokens, four seeds per GGUF. Their cost in bits is the
  sum of −log₂ p over the sampled tokens.
- **Memory:** the GGUF's size plus one Q8_0 KV slot at 4,096 tokens (34 bytes per 32 values, K
  and V, every layer). Before scratch buffers (DESIGN.md, *Memory*).

## Results

To come: the runs are in progress.
