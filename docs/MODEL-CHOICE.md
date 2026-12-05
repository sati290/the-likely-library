# Model and quantization: the measurements

Phase 0.5's comparison of the candidate GGUFs (ROADMAP.md, _0.5_). The decision, **135M Q8_0 at
context 4,096**, and its reasons are in [DESIGN.md](DESIGN.md), _Model and weights_; this file holds the numbers behind it and how
they were made. Measured 2026-12-04/05.

## How

`python tools/measure.py` (tools/README.md), edition `dev`, llama.cpp `v1.1.1` built by
`weights.py`, on a 12-core desktop CPU (AVX-512). Every GGUF is ours (`editions/dev.toml`): same
recipe, so the candidates differ only in model and type. Q5_0 joined the four planned candidates
once 135M Q4_0 turned out to lose far more than expected: it is the next standard type up, in
blocks of 32 like Q4_0 and Q8_0, so it fits any row size.

- **Bits per token** = log₂ of `llama-perplexity`'s final PPL estimate: the average address length
  per token, the library's own measure. Context 4,096, the library's; llama-perplexity scores the
  second half of each chunk, so every scored token has 2,048–4,095 tokens of context. Again at
  context 512 (256–511 tokens of context), for a document's first pages (`--ctx 512`), and for
  135M Q8_0 at every doubling up to the trained context, 8,192 (`llama.context_length`). The chunks don't start
  with token 0 (SmolLM2's GGUF has `add_bos_token = false`), unlike a document. Flash attention on
  for every run, so the two KV types differ only in the cache.
- **Corpus** (`tools/measure.toml`, every file pinned by commit and SHA-256), three slices:
  - `wiki`: wikitext-2-raw's test split (llama.cpp's usual perplexity text), 1.29 M characters.
  - `fiction`: _Pride and Prejudice_ and _The Adventures of Sherlock Holmes_ (Project Gutenberg,
    hard-wrapped lines), 1.25 M characters.
  - `code`: CPython 3.13.0's `Lib/argparse.py` and `Objects/listobject.c`, 0.23 M characters.

  Probably all in SmolLM2's training data: good for ranking the candidates against each other, not
  as an absolute score. Standard errors are about ±0.01 bits/token on `wiki` and `fiction` and
  ±0.02 on `code`; differences between candidates on the same text are far tighter than that,
  since the errors are strongly correlated.

- **Samples:** random documents from token 0, temperature 1 with no other sampler (what decoding
  random bits gives), Q8_0 KV. Four 256-token samples per GGUF to read
  ([MODEL-CHOICE-samples.md](MODEL-CHOICE-samples.md)), and eight whole documents per quantized
  GGUF, up to the 4,096-token cap. Cost = Σ −log₂ p over the sampled tokens. Sampled through
  llama.cpp's C API in our own code: `llama-completion` can't start a document at token 0 (it
  stops at once when the prompt ends in end-of-text).
- **Memory:** the GGUF's size plus one Q8_0 KV slot at 4,096 tokens (34 bytes per 32 values, K
  and V, every layer). Before scratch buffers (DESIGN.md, _Memory_).

## Results

### Bits per token, context 4,096

Mean over the three slices. Samples: the cost in bits of each 256-token sample. Memory in MB.

| GGUF      | KV   |  wiki | fiction |  code |      mean |             samples | weights |  KV | peak |
| --------- | ---- | ----: | ------: | ----: | --------: | ------------------: | ------: | --: | ---: |
| 135M F32  | f16  | 3.724 |   3.966 | 1.942 | **3.211** | 1602 1144 1157 1581 |     540 |  50 |  590 |
| 135M Q8_0 | f16  | 3.729 |   3.972 | 1.946 | **3.216** |                     |         |     |      |
| 135M Q8_0 | q8_0 | 3.729 |   3.973 | 1.946 | **3.216** |  1267 959 1107 1328 |     145 |  50 |  195 |
| 135M Q5_0 | f16  | 3.806 |   4.054 | 2.009 | **3.290** |                     |         |     |      |
| 135M Q5_0 | q8_0 | 3.806 |   4.055 | 2.010 | **3.290** | 1534 1507 1105 2250 |     105 |  50 |  155 |
| 135M Q4_0 | f16  | 4.087 |   4.345 | 2.196 | **3.543** |                     |         |     |      |
| 135M Q4_0 | q8_0 | 4.087 |   4.345 | 2.197 | **3.543** | 1496 1785 1199 1760 |      92 |  50 |  142 |
| 360M F32  | f16  | 3.301 |   3.689 | 1.653 | **2.881** |  500 1402 1190 1146 |    1449 |  89 | 1538 |
| 360M Q8_0 | f16  | 3.306 |   3.694 | 1.658 | **2.886** |                     |         |     |      |
| 360M Q8_0 | q8_0 | 3.306 |   3.696 | 1.658 | **2.887** |  1110 1477 333 1351 |     386 |  89 |  476 |
| 360M Q5_0 | f16  | 3.362 |   3.747 | 1.694 | **2.934** |                     |         |     |      |
| 360M Q5_0 | q8_0 | 3.362 |   3.747 | 1.693 | **2.934** |  2541 1450 1207 134 |     268 |  89 |  358 |
| 360M Q4_0 | f16  | 3.520 |   3.911 | 1.804 | **3.078** |                     |         |     |      |
| 360M Q4_0 | q8_0 | 3.520 |   3.911 | 1.805 | **3.079** |  1520 1816 2460 221 |     229 |  89 |  318 |

### Bits per token, context 512

f16 KV. The last column is the extra cost against context 4,096.

| GGUF      |  wiki | fiction |  code |      mean | vs 4,096 |
| --------- | ----: | ------: | ----: | --------: | -------: |
| 135M F32  | 4.051 |   4.079 | 2.213 | **3.448** |   +0.237 |
| 135M Q8_0 | 4.057 |   4.084 | 2.218 | **3.453** |   +0.237 |
| 135M Q5_0 | 4.133 |   4.161 | 2.285 | **3.526** |   +0.237 |
| 135M Q4_0 | 4.391 |   4.431 | 2.474 | **3.765** |   +0.223 |
| 360M F32  | 3.600 |   3.796 | 1.894 | **3.097** |   +0.215 |
| 360M Q8_0 | 3.604 |   3.802 | 1.899 | **3.102** |   +0.216 |
| 360M Q5_0 | 3.655 |   3.854 | 1.937 | **3.149** |   +0.215 |
| 360M Q4_0 | 3.811 |   4.001 | 2.054 | **3.289** |   +0.211 |

### Bits per token by context

f16 KV. At context c, scored tokens see c/2 to c−1 tokens. KV is one Q8_0 slot at that context,
in MB. 8,192 is past the library's 4,096 cap: what a longer cap or a wider rolling-context window
would buy.

**Read across contexts with care.** Unlike the comparisons between GGUFs, which score the same
tokens, each row here scores different text:

- **Different tokens:** llama-perplexity cuts a slice into whole chunks of c tokens, drops the
  remainder and scores the second half of each chunk. Each context scores a different half of the
  corpus and drops a different tail: `code` has 124 chunks at 512 but 7 at 8,192, which leave
  ~6,000 of its ~63,500 tokens unscored.
- **Unrelated context:** each slice is several documents joined end to end (wikitext's ~60
  articles, two novels, two source files). At 4,096 and 8,192 the context often reaches back into
  an unrelated document, which a library document never does, so this understates (or otherwise
  misstates) what long context is worth within one document.

So the large steps (512 → 1,024 → 2,048) are real, but the small ones (about ±0.03 bits/token)
are the size of the text-selection effect and of the slices' standard errors: 360M Q5_0's `code`
is even slightly cheaper at 2,048 than at 4,096. Settling them needs cost by position, from token
0, within each document.

| GGUF      | context |  wiki | fiction |  code |      mean | vs 4,096 |  KV |
| --------- | ------: | ----: | ------: | ----: | --------: | -------: | --: |
| 135M Q8_0 |     512 | 4.057 |   4.084 | 2.218 | **3.453** |   +0.237 |   6 |
| 135M Q8_0 |   1,024 | 3.900 |   4.032 | 2.031 | **3.321** |   +0.105 |  13 |
| 135M Q8_0 |   2,048 | 3.776 |   4.006 | 1.960 | **3.248** |   +0.032 |  25 |
| 135M Q8_0 |   4,096 | 3.729 |   3.972 | 1.946 | **3.216** |          |  50 |
| 135M Q8_0 |   8,192 | 3.713 |   3.942 | 1.896 | **3.184** |   −0.032 | 100 |
| 360M Q5_0 |   2,048 | 3.402 |   3.779 | 1.692 | **2.958** |   +0.024 |  45 |

### Whole random documents

Eight per GGUF (seeds 11–18), up to 4,096 tokens, Q8_0 KV. Bits per token over all their tokens.

| GGUF      | ended | tokens (each document)                 | bits/token |
| --------- | ----: | -------------------------------------- | ---------: |
| 135M Q8_0 |   5/8 | 489 646 184 4096 15 4096 4096 890      |       7.57 |
| 135M Q5_0 |   4/8 | 4096 3262 8 4096 4096 439 2719 4096    |       7.00 |
| 135M Q4_0 |   5/8 | 4096 11 4096 4096 15 46 469 90         |       6.38 |
| 360M Q8_0 |   6/8 | 223 4096 4082 372 1245 2857 4096 630   |       7.18 |
| 360M Q5_0 |   7/8 | 4096 508 867 577 749 1106 393 1138     |       7.79 |
| 360M Q4_0 |   5/8 | 3834 3262 1445 4096 4096 2857 335 4096 |       7.25 |

## What the numbers say

- **Q8_0 KV is free:** at most +0.002 bits/token against f16, on every GGUF and slice. The int8
  KV cache (DESIGN.md, _Memory_) holds. These runs had llama.cpp's KV rotation on (found in
  Phase 1); without it, as our engine runs, the difference is negligible (DESIGN.md, _Model and
  weights_).
- **Q8_0 weights are as good as f32:** +0.005 bits/token on both models.
- **Q4_0 is expensive, Q5_0 is not:** against Q8_0, Q4_0 costs +0.33 bits/token on 135M (+10%)
  and +0.19 on 360M (+7%); Q5_0 costs +0.07 and +0.05 (2%). The smaller model suffers more.
- **The model matters most:** 360M is 0.33 bits/token (10%) better than 135M at Q8_0, and every
  360M file beats every 135M file, f32 included: 360M Q4_0 (3.079) is better than 135M f32 (3.211).
- **Per page:** a 256-token page of corpus-like text costs about 823 bits with 135M Q8_0, 751 with
  360M Q5_0 and 739 with 360M Q8_0: a find address about 14 base32 characters shorter per page
  with 360M.
- **Peak memory against bits** (best file under each budget): ~155 MB 135M Q5_0 (3.290), ~195 MB
  135M Q8_0 (3.216), ~320 MB 360M Q4_0 (3.079), ~360 MB 360M Q5_0 (2.934), ~480 MB 360M Q8_0
  (2.887). From 360M Q4_0 to Q5_0, 40 MB buys 0.145 bits/token; from Q5_0 to Q8_0, 118 MB buys
  0.047.
- **Short context:** at 512, every file costs about 0.21–0.24 bits/token more than at 4,096; the
  ranking is the same (135M gains slightly more from long context than 360M).
- **Longer context keeps paying, slowly** (within the limits above): on 135M Q8_0 each doubling
  saves 0.132, 0.073, 0.032, then 0.032 bits/token (512 → 8,192), while the KV cache doubles each
  time. From 4,096 to 8,192,
  50 MB more KV buys 1% (`code` −0.050, `fiction` −0.030, `wiki` −0.016). 135M Q8_0 at 8,192 (3.184,
  ~245 MB peak) is still far from 360M Q5_0 at 2,048 (2.958, ~313 MB peak).
- **360M Q5_0 at 2,048 instead of 4,096** costs about +0.024 bits/token and saves 45 MB of KV: the
  cheapest way to 360M's quality (~313 MB peak, against 358 at 4,096).
- **Random documents often end on their own:** 32 of 48 ended before the cap, from 8 tokens to
  4,082 (median length of those that ended: ~600 tokens). Eight per file is too few to rank the files on
  this; the point is that it's common for every one of them. This contradicts DESIGN.md's earlier
  expectation that random documents rarely end (the POC's one long sample ran 2,560 tokens).
- **Random documents cost 6–8 bits/token,** about twice corpus text: a temperature-1 sample drifts
  into high-entropy text (names, lists, code, other scripts), which then costs what it is. The
  256-token samples cost 4–6 bits/token over their opening stretch. Not a quality ranking: a
  better model doesn't make its own samples cheaper.
- **By eye** ([MODEL-CHOICE-samples.md](MODEL-CHOICE-samples.md)): Q8_0 and Q5_0 read alike, a mix
  of plausible web pages, code and junk, as expected from small models at temperature 1. Q4_0
  shows more word salad (135M seed 2, 360M seed 3) and the one long repetition loop (360M seed 4).
  Four samples per file are enough to see Q4_0's damage, not to tell Q5_0 from Q8_0.

## Not measured here

- **Speed:** needs the engine (Phase 1). Reading every weight once per token bounds it, so it
  scales roughly with the GGUF: by the roadmap's estimate (10–15 ms/token for 145 MB), about 18–28
  ms/token for 360M Q5_0 and 27–40 for 360M Q8_0, one thread, before attention.
- **The memory budget:** set after the choice at 200 MB peak, scratch included (DESIGN.md,
  _Memory_). Peak here is before scratch buffers.
- **Download size:** every visitor downloads the weights once: 145 MB (135M Q8_0), 268 MB (360M
  Q5_0), 386 MB (360M Q8_0).
- **Engine cost:** a Q8_0 file needs one weight kernel; Q5_0 and Q4_0 files need their own plus
  Q8_0 (the tied embedding is pinned to Q8_0). Q5_0's kernel is Q4_0's plus a fifth bit from a
  32-bit mask.
