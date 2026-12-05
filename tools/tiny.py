#!/usr/bin/env python3
"""The tiny test model: a Llama GGUF shaped like SmolLM2-135M, small enough to commit
(docs/ENGINE.md, *Validation*).

    python tools/tiny.py                 write engine/testdata/tiny.gguf and print its SHA-256

2 layers, width 64, 2 query heads sharing 1 KV head (head size 32), FFN 64, tied embedding, all
matrices Q8_0 and norms F32, as in our Q8_0 GGUF. The vocabulary is byte-level BPE (`gpt2`, `smollm`
pre-tokenizer): <|endoftext|> (id 0: BOS, EOS and unknown, as in SmolLM2), the 256 bytes, and
SmolLM2's first 43 merges, 300 tokens in all.

Weights are uniform random from Python's `random.Random(SEED)` (Mersenne Twister, whose `random()`
stream Python keeps stable), quantized by gguf-py (the version pinned in uv.lock, the same as the
pinned llama.cpp's), so the file is rebuilt byte for byte. Golden logits from llama.cpp:
`python tools/reference.py tiny`.
"""

import hashlib
import random
import subprocess
import sys
from pathlib import Path

import weights
from weights import ROOT

OUT = ROOT / "engine" / "testdata" / "tiny.gguf"
SEED = 20261205
N_LAYER, DIM, N_HEAD, N_KV_HEAD, FFN = 2, 64, 2, 1, 64
HEAD_DIM = DIM // N_HEAD
# SmolLM2's first merges, in rank order (each one's parts are bytes or earlier merges).
MERGES = ["Ġ t", "Ġ a", "i n", "h e", "Ġ Ġ", "r e", "o n", "e r", "Ġt he", "a t", "Ġ s", "Ġ o",
          "e n", "Ġ c", "e s", "Ġ w", "n d", "i t", "o r", "i s", "a l", "Ġ p", "in g", "Ġ f",
          "a n", "e d", "Ġ b", "o u", "a r", "Ġ in", "Ġo f", "Ġ m", "Ġa nd", "i on", "i c", "Ġ d",
          "Ġt o", "ĠĠ ĠĠ", "l e", "r o", "a s", "en t", "Ġ h"]


def byte_chars() -> list[str]:
    """GPT-2's bytes_to_unicode: byte b's character in a byte-level BPE vocabulary."""
    keep = [*range(ord("!"), ord("~") + 1), *range(ord("¡"), ord("¬") + 1),
            *range(ord("®"), ord("ÿ") + 1)]
    chars, extra = {}, 0
    for b in range(256):
        if b in keep:
            chars[b] = chr(b)
        else:
            chars[b] = chr(256 + extra)
            extra += 1
    return [chars[b] for b in range(256)]


def vocab() -> tuple[list[str], list[int]]:
    tokens = ["<|endoftext|>", *byte_chars()]
    for m in MERGES:
        a, b = m.split(" ")
        assert a in tokens and b in tokens and a + b not in tokens, m
        tokens.append(a + b)
    types = [3] + [1] * (len(tokens) - 1)  # control, then normal
    return tokens, types


def main() -> int:
    if Path(sys.prefix).resolve() != weights.VENV.resolve():
        try:
            weights.ensure_venv()
        except weights.Failed as e:
            print(f"error: {e}", file=sys.stderr)
            return 1
        return subprocess.run([weights.VENV_PYTHON, __file__, *sys.argv[1:]]).returncode

    import gguf
    import numpy as np

    rng = random.Random(SEED)

    def uniform(rows: int, cols: int, std: float) -> np.ndarray:
        """rows × cols (ggml's ne = [cols, rows]), uniform with standard deviation `std`."""
        a = std * 3 ** 0.5
        return np.array([(2 * rng.random() - 1) * a for _ in range(rows * cols)],
                        dtype=np.float32).reshape(rows, cols)

    def norm(n: int) -> np.ndarray:
        return (1 + uniform(1, n, 0.05)).reshape(n)

    tokens, types = vocab()
    q8 = gguf.GGMLQuantizationType.Q8_0
    w = gguf.GGUFWriter(OUT, "llama")
    w.add_name("tiny")
    w.add_block_count(N_LAYER)
    w.add_context_length(8192)
    w.add_embedding_length(DIM)
    w.add_feed_forward_length(FFN)
    w.add_head_count(N_HEAD)
    w.add_head_count_kv(N_KV_HEAD)
    w.add_rope_freq_base(100000.0)
    w.add_layer_norm_rms_eps(1e-5)
    w.add_key_length(HEAD_DIM)
    w.add_value_length(HEAD_DIM)
    w.add_vocab_size(len(tokens))
    w.add_rope_dimension_count(HEAD_DIM)
    w.add_file_type(gguf.LlamaFileType.MOSTLY_Q8_0)
    w.add_quantization_version(gguf.GGML_QUANT_VERSION)
    w.add_tokenizer_model("gpt2")
    w.add_tokenizer_pre("smollm")
    w.add_token_list(tokens)
    w.add_token_types(types)
    w.add_token_merges(MERGES)
    w.add_bos_token_id(0)
    w.add_eos_token_id(0)
    w.add_unk_token_id(0)
    w.add_add_bos_token(False)
    w.add_add_space_prefix(False)

    def matrix(name: str, rows: int, cols: int, std: float) -> None:
        w.add_tensor(name, gguf.quants.quantize(uniform(rows, cols, std), q8), raw_dtype=q8)

    # Embedding rows of rms 0.25, so the tied output's logits have a spread of about 2; matrices
    # of std 1/sqrt(inputs), so each keeps its input's scale.
    matrix("token_embd.weight", len(tokens), DIM, 0.25)
    kv = N_KV_HEAD * HEAD_DIM
    for i in range(N_LAYER):
        b = f"blk.{i}"
        w.add_tensor(f"{b}.attn_norm.weight", norm(DIM))
        matrix(f"{b}.attn_q.weight", DIM, DIM, DIM ** -0.5)
        matrix(f"{b}.attn_k.weight", kv, DIM, DIM ** -0.5)
        matrix(f"{b}.attn_v.weight", kv, DIM, DIM ** -0.5)
        matrix(f"{b}.attn_output.weight", DIM, DIM, DIM ** -0.5)
        w.add_tensor(f"{b}.ffn_norm.weight", norm(DIM))
        matrix(f"{b}.ffn_gate.weight", FFN, DIM, DIM ** -0.5)
        matrix(f"{b}.ffn_up.weight", FFN, DIM, DIM ** -0.5)
        matrix(f"{b}.ffn_down.weight", DIM, FFN, FFN ** -0.5)
    w.add_tensor("output_norm.weight", norm(DIM))

    OUT.parent.mkdir(parents=True, exist_ok=True)
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()
    data = OUT.read_bytes()
    print(f"{OUT.relative_to(ROOT).as_posix()}: {len(data):,} bytes, "
          f"sha256 {hashlib.sha256(data).hexdigest()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
