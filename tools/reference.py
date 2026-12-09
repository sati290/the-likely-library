#!/usr/bin/env python3
"""llama.cpp reference dumps for the engine (Phase 1, docs/architecture.md#validation).

    python tools/reference.py tokens                 each corpus slice's tokens, as llama-perplexity
                                                     tokenizes them (for `likely ppl`)
    python tools/reference.py logits [NAME...]       llama.cpp's logits, one token at a time from
                                                     token 0, on the start of each slice
    python tools/reference.py trace                  token 0 through llama.cpp and `likely trace`
                                                     (Q8_0): every intermediate tensor compared, up
                                                     to the first Q8_0 rounding that differs; both
                                                     saved, for likely-engine-validation's tests
    python tools/reference.py tiny                   the tiny test model's golden logits, into
                                                     engine/testdata/ (tools/tiny.py writes the model)

NAME is a GGUF from the edition record (default: SmolLM2-135M-Q8_0 and SmolLM2-135M-F32). The Q8_0
GGUF runs with a Q8_0 KV cache and flash attention; an F32 GGUF with an f32 KV cache and no flash
attention, so nothing is rounded below f32. Takes --edition (default dev) and, for logits, --n
(tokens per slice, default 512) and --rot.

llama.cpp (since v1.1.1's base) rotates Q, K and V by a 64 × 64 Hadamard matrix before a quantized
KV cache, and the attention output back. Our engine doesn't, so the dumps turn it off
(LLAMA_ATTN_ROT_DISABLE=1); --rot leaves it on, as measure.py ran, into files tagged `.rot`.

Files, in .cache/reference/, all .npy (numpy.save; docs/decisions/0023-npy-reference-files.md):
- <slice>.tokens.npy: the slice's token ids, int32, [count].
- <GGUF tag>.<slice>.n<N>[.rot].inputs.npy: the n input ids, int32, [n]: token 0, then the slice's
  first n - 1 tokens.
- <GGUF tag>.<slice>.n<N>[.rot].logits.npy: llama.cpp's logits, float32, [n, vocab], row i the
  logits after input i.
And token0.trace (ours) and token0.llama.trace (llama.cpp's), in `likely trace`'s format (per
tensor: u32 name length, the name, u32 count, the f32s). `tiny` writes engine/testdata/tiny.n32.*.
"""

import argparse
import os
import struct
import subprocess
import sys
from pathlib import Path

import measure
import weights
from weights import CACHE, Failed

OUT = CACHE / "reference"
DEFAULT = ["SmolLM2-135M-Q8_0", "SmolLM2-135M-F32"]
GGML = {"f32": 0, "q8_0": 8}


def model(lib, path: Path):
    m = lib.llama_model_load_from_file(str(path).encode(), lib.llama_model_default_params())
    if not m:
        raise Failed(f"llama.cpp couldn't load {path.name}")
    return m


def bind(lib):
    import ctypes as C
    for name, res, args in [
        ("llama_tokenize", C.c_int32, [C.c_void_p, C.c_char_p, C.c_int32, C.POINTER(C.c_int32),
                                       C.c_int32, C.c_bool, C.c_bool]),
        ("llama_vocab_get_add_bos", C.c_bool, [C.c_void_p]),
        ("llama_vocab_bos", C.c_int32, [C.c_void_p]),
    ]:
        fn = getattr(lib, name)
        fn.restype, fn.argtypes = res, args


def tokenize(lib, vocab, text: str, add_special: bool = True) -> list[int]:
    """common_tokenize(ctx, text, add_special, parse_special=false); add_special as
    llama-perplexity by default."""
    import ctypes as C
    data = text.encode("utf-8")
    n = lib.llama_tokenize(vocab, data, len(data), None, 0, add_special, False)
    if n >= 0:  # no tokens
        return []
    buf = (C.c_int32 * -n)()
    m = lib.llama_tokenize(vocab, data, len(data), buf, -n, add_special, False)
    if m != -n:
        raise Failed("llama_tokenize failed")
    return list(buf)


def save(path: Path, array) -> None:
    """numpy.save through a temporary file, so an interrupted run leaves nothing half-written."""
    import numpy as np

    tmp = path.with_name(path.name + ".tmp")
    with open(tmp, "wb") as f:
        np.save(f, array)
    tmp.replace(path)


def cmd_tokens(rec, cfg, args) -> dict[str, list[int]]:
    """The slices' tokens; any GGUF of the model gives the same (the tokenizer is in its metadata)."""
    import numpy as np

    out = {}
    paths = measure.slices(cfg)
    todo = {s: p for s, p in paths.items() if not (OUT / f"{s}.tokens.npy").exists()}
    if todo:
        g = measure.candidates(rec, [DEFAULT[0]])[0]
        lib = measure.llama_lib()
        bind(lib)
        m = model(lib, weights.gguf_path(g["name"]))
        vocab = lib.llama_model_get_vocab(m)
        OUT.mkdir(parents=True, exist_ok=True)
        for s, p in todo.items():
            toks = tokenize(lib, vocab, p.read_text(encoding="utf-8"))
            save(OUT / f"{s}.tokens.npy", np.array(toks, dtype="<i4"))
        lib.llama_model_free(m)
    for s in paths:
        path = OUT / f"{s}.tokens.npy"
        out[s] = np.load(path).tolist()
        print(f"  {s}: {len(out[s]):,} tokens, {path}")
    return out


def run_logits(lib, m, inputs: list[int], n_vocab: int, kv: str):
    """llama.cpp's logits after each input, one token at a time from position 0: f32 KV without
    flash attention, or Q8_0 KV with it."""
    import ctypes as C

    import numpy as np

    cp = lib.llama_context_default_params()
    cp.n_ctx = len(inputs)
    cp.flash_attn_type = 0 if kv == "f32" else 1
    cp.type_k = cp.type_v = GGML[kv]
    ctx = lib.llama_init_from_model(m, cp)
    rows = np.empty((len(inputs), n_vocab), dtype="<f4")
    for i, t in enumerate(inputs):
        one = (C.c_int32 * 1)(t)
        if lib.llama_decode(ctx, lib.llama_batch_get_one(one, 1)) != 0:
            raise Failed("llama_decode failed")
        rows[i] = np.ctypeslib.as_array(lib.llama_get_logits_ith(ctx, -1), (n_vocab,))
    lib.llama_free(ctx)
    return rows


def cmd_logits(rec, cfg, args) -> None:
    import numpy as np

    tokens = cmd_tokens(rec, cfg, args)
    for g in measure.candidates(rec, args.names or DEFAULT):
        f32 = g.get("type") is None  # converted, not quantized: the F32 GGUF
        kv = "f32" if f32 else "q8_0"
        lib = None
        for s, toks in tokens.items():
            rot = ".rot" if args.rot and not f32 else ""
            stem = f"{measure.tag(g)}.{s}.n{args.n}{rot}"
            out = OUT / f"{stem}.logits.npy"
            if out.exists():
                print(f"  {out.name}: done")
                continue
            if lib is None:
                lib = measure.llama_lib()
                m = model(lib, weights.gguf_path(g["name"]))
                n_vocab = lib.llama_vocab_n_tokens(lib.llama_model_get_vocab(m))
            inputs = [0] + toks[:args.n - 1]
            save(OUT / f"{stem}.inputs.npy", np.array(inputs, dtype="<i4"))
            save(out, run_logits(lib, m, inputs, n_vocab, kv))
            print(f"  {out.name}: {args.n} tokens, KV {kv}, flash attention {'off' if f32 else 'on'}")
        if lib is not None:
            lib.llama_model_free(m)


def cmd_trace(rec, cfg, args) -> None:
    """Token 0 through both, tensor by tensor (llama.cpp's names, from its eval callback). Values
    agree to float-order precision until some Q8_0 activation rounding differs (a near-tie, from a
    last-bit difference), after which the difference spreads: the report shows where."""
    import ctypes as C

    import numpy as np

    g = measure.candidates(rec, [DEFAULT[0]])[0]

    class Tensor(C.Structure):  # struct ggml_tensor at the pinned commit (ggml/include/ggml.h)
        _fields_ = [("type", C.c_int), ("buffer", C.c_void_p), ("ne", C.c_int64 * 4),
                    ("nb", C.c_size_t * 4), ("op", C.c_int), ("op_params", C.c_int32 * 16),
                    ("flags", C.c_int32), ("src", C.c_void_p * 10), ("view_src", C.c_void_p),
                    ("view_offs", C.c_size_t), ("data", C.c_void_p), ("name", C.c_char * 64),
                    ("extra", C.c_void_p), ("padding", C.c_char * 8)]

    ref = {}

    def cb(tp, ask, _):
        t = tp.contents
        if not ask and t.type == 0 and t.data and t.nb[0] == 4 and t.nb[1] == 4 * t.ne[0]:
            n = t.ne[0] * t.ne[1] * t.ne[2] * t.ne[3]
            ref[t.name.decode()] = np.ctypeslib.as_array(C.cast(t.data, C.POINTER(C.c_float)), (n,)).copy()
        return True

    lib = measure.llama_lib()
    m = model(lib, weights.gguf_path(g["name"]))
    cp = lib.llama_context_default_params()
    cp.n_ctx = 16
    cp.flash_attn_type = 1
    cp.type_k = cp.type_v = GGML["q8_0"]
    keep = C.CFUNCTYPE(C.c_bool, C.POINTER(Tensor), C.c_bool, C.c_void_p)(cb)
    cp.cb_eval = C.cast(keep, C.c_void_p)
    ctx = lib.llama_init_from_model(m, cp)
    if lib.llama_decode(ctx, lib.llama_batch_get_one((C.c_int32 * 1)(0), 1)) != 0:
        raise Failed("llama_decode failed")

    OUT.mkdir(parents=True, exist_ok=True)
    with open(OUT / "token0.llama.trace", "wb") as f:  # `likely trace`'s format
        for name, x in ref.items():
            f.write(struct.pack("<I", len(name)) + name.encode())
            f.write(struct.pack("<I", len(x)) + x.astype("<f4").tobytes())
    out = OUT / "token0.trace"
    likely = weights.ROOT / "engine" / "target" / "release" / f"likely{weights.EXE}"
    subprocess.run([str(likely), "trace", str(weights.gguf_path(g["name"])), str(out)], check=True)
    data, i, ours = out.read_bytes(), 0, {}
    while i < len(data):
        n, = struct.unpack_from("<I", data, i)
        name = data[i + 4:i + 4 + n].decode()
        i += 4 + n
        k, = struct.unpack_from("<I", data, i)
        ours[name] = np.frombuffer(data, "<f4", k, i + 4)
        i += 4 + 4 * k

    def rounded(x):  # Q8_0's x × (1/d) before rounding, per value
        b = x.reshape(-1, 32)
        d = np.abs(b).max(1) / np.float32(127)
        return (b * np.where(d != 0, np.float32(1) / d, 0).astype(np.float32)[:, None]).ravel()

    flipped = False
    for name, x in ours.items():
        if name not in ref:
            continue
        rel = float(np.abs(ref[name] - x).max() / max(np.abs(ref[name]).max(), 1e-30))
        line = f"  {name}: max |Δ| / max |x| = {rel:.1e}"
        if name.startswith(("attn_norm", "ffn_norm")) and not flipped:
            a, b = rounded(ref[name]), rounded(x)
            diff = np.flatnonzero(np.round(a) != np.round(b))
            if len(diff):
                flipped = True
                line += f"  <- first Q8_0 rounding that differs: {a[diff[0]]:.6f} vs {b[diff[0]]:.6f}"
        print(line)
        if flipped and name.startswith("l_out"):
            print("  (from here on the difference spreads)")
            break
    lib.llama_free(ctx)
    lib.llama_model_free(m)


TINY = weights.ROOT / "engine" / "testdata"
TINY_N = 32  # inputs: the tests read tiny.n32.*
# Also in engine/likely-engine/tests/tiny.rs (TEXT), to check the tokenizer.
TINY_TEXT = "The library holds every text there is, and each one has an address of its own."


def cmd_tiny(rec, cfg, args) -> None:
    """The tiny test model (tools/tiny.py) through llama.cpp, as `logits` runs the Q8_0 GGUF:
    logits for token 0, then TINY_TEXT's first TINY_N − 1 tokens."""
    import numpy as np

    if args.rot:
        raise Failed("the tiny model's golden logits run with the KV rotation off: no --rot")
    n = TINY_N
    lib = measure.llama_lib()
    bind(lib)
    m = model(lib, TINY / "tiny.gguf")
    vocab = lib.llama_model_get_vocab(m)
    toks = tokenize(lib, vocab, TINY_TEXT)
    if len(toks) < n - 1:
        raise Failed(f"TINY_TEXT is {len(toks)} tokens, fewer than {n - 1}")
    inputs = [0] + toks[:n - 1]
    stem = f"tiny.n{n}"
    save(TINY / f"{stem}.inputs.npy", np.array(inputs, dtype="<i4"))
    save(TINY / f"{stem}.logits.npy", run_logits(lib, m, inputs, lib.llama_vocab_n_tokens(vocab), "q8_0"))
    lib.llama_model_free(m)
    print(f"  {stem}: {len(toks)} tokens in the text, {n} inputs, KV q8_0, flash attention on")


def main() -> int:
    if (code := weights.rerun_in_venv(__file__)) is not None:
        return code
    sys.stdout.reconfigure(line_buffering=True, encoding="utf-8")
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--edition", default="dev")
    p.add_argument("cmd", choices=["tokens", "logits", "trace", "tiny"])
    p.add_argument("names", nargs="*", help="GGUFs from the record")
    p.add_argument("--n", type=int, default=512, help="tokens per slice (logits)")
    p.add_argument("--rot", action="store_true", help="leave llama.cpp's KV rotation on")
    args = p.parse_args()
    want = "0" if args.rot else "1"
    if os.environ.get("LLAMA_ATTN_ROT_DISABLE") != want:
        # llama.dll reads it with its own C runtime's getenv, which doesn't see os.environ changes
        # made after start: run again with it in the environment.
        env = dict(os.environ, LLAMA_ATTN_ROT_DISABLE=want)
        return subprocess.run([sys.executable, __file__, *sys.argv[1:]], env=env).returncode
    try:
        {"tokens": cmd_tokens, "logits": cmd_logits, "trace": cmd_trace, "tiny": cmd_tiny}[args.cmd](
            weights.load(args.edition), measure.config(), args)
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
