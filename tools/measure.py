#!/usr/bin/env python3
"""Phase 0.5's measurements: the candidate GGUFs, run with llama.cpp (the pinned build).

    python tools/measure.py corpus              fetch and prepare the corpus (tools/measure.toml)
    python tools/measure.py ppl [NAME...]       bits per token on each slice, per KV cache type
    python tools/measure.py samples [NAME...]   random documents at temperature 1, to read by eye
    python tools/measure.py documents [NAME...] whole random documents: length, end-of-text, cost
    python tools/measure.py report [NAME...]    all of the above, then a table (the default)

NAME is a GGUF from the edition record (default: every one). All commands take --edition
(default dev). Builds what's missing first (`weights.py build`, lazy).

Bits per token = log2 of llama-perplexity's final estimate: the library's own measure, the average
address length per token. Samples come from llama.cpp's C API (llama.dll, through ctypes), with
the sampling in our own code. Results go in .cache/measure/: every run under a name made of the
GGUF's hash and a key over everything else that decides it (the llama.cpp commit, the command's
settings, the slice's text or the sampler's version), so a finished run is not run again and a
changed one is; plus report.md and samples.md.
"""

import argparse
import hashlib
import io
import json
import math
import os
import re
import shlex
import subprocess
import sys
import tomllib
import urllib.request
import zipfile
from pathlib import Path

import weights
from weights import BIN, CACHE, EXE, ROOT, Failed

CONFIG = ROOT / "tools" / "measure.toml"
CORPUS = CACHE / "corpus"
OUT = CACHE / "measure"


def config() -> dict:
    with open(CONFIG, "rb") as f:
        return tomllib.load(f)


# --- Corpus -------------------------------------------------------------------------------------

def to_text(data: bytes, entry: dict) -> str:
    if "member" in entry:
        data = zipfile.ZipFile(io.BytesIO(data)).read(entry["member"])
    text = data.decode("utf-8").removeprefix("﻿").replace("\r\n", "\n")
    if entry.get("gutenberg"):
        start = re.search(r"^\*\*\* ?START OF .*$", text, re.M)
        end = re.search(r"^\*\*\* ?END OF .*$", text, re.M)
        if not (start and end):
            raise Failed(f"{entry['url']}: no Gutenberg START/END lines")
        text = text[start.end():end.start()].strip("\n") + "\n"
    return text


def fetch(entry: dict) -> bytes:
    """One corpus file, downloaded once into .cache/corpus/src/ and checked against its hash."""
    path = CORPUS / "src" / hashlib.sha256(entry["url"].encode()).hexdigest()[:16]
    if not path.exists():
        print(f"  downloading {entry['url']}")
        path.parent.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(entry["url"]) as r:
            data = r.read()
        tmp = path.with_suffix(".tmp")
        tmp.write_bytes(data)
        tmp.replace(path)
    if not weights.check_file(path, entry["sha256"], quiet=True):
        path.unlink()
        raise Failed(f"{entry['url']}: hash mismatch (deleted, run again to re-download)")
    return path.read_bytes()


def slices(cfg: dict) -> dict[str, Path]:
    """The corpus as one text file per slice, in record order. Rebuilt every time (it's quick):
    the files are hash-checked, and the text follows from them and this script."""
    texts: dict[str, list[str]] = {}
    for entry in cfg["corpus"]:
        texts.setdefault(entry["slice"], []).append(to_text(fetch(entry), entry))
    out = {}
    for name, parts in texts.items():
        path = CORPUS / f"{name}.txt"
        text = "\n".join(parts)
        if not path.exists() or path.read_text(encoding="utf-8") != text:
            path.write_text(text, encoding="utf-8", newline="\n")
        out[name] = path
    return out


def cmd_corpus(rec, cfg, args) -> None:
    for name, path in slices(cfg).items():
        text = path.read_text(encoding="utf-8")
        print(f"  {name}: {len(text):,} characters, {path}")


# --- Runs ---------------------------------------------------------------------------------------

def run_logged(cmd: list[str], log: Path, done: str) -> str:
    """Run a llama.cpp tool into a log file, unless the log is already there and contains `done`.
    The log is written next to its final name and moved there only on success."""
    if log.exists() and done in (text := log.read_text(encoding="utf-8", errors="replace")):
        return text
    log.parent.mkdir(parents=True, exist_ok=True)
    tmp = log.with_suffix(".tmp")
    print("  $ " + " ".join(shlex.quote(str(c)) for c in cmd), flush=True)
    with open(tmp, "w", encoding="utf-8") as f:
        r = subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT)
    text = tmp.read_text(encoding="utf-8", errors="replace")
    if r.returncode != 0 or done not in text:
        raise Failed(f"failed ({r.returncode}), see {tmp}")
    tmp.replace(log)
    return text


def tag(g: dict) -> str:
    return f"{g['name']}@{g['sha256'][:8]}"


def key(*parts) -> str:
    """A short hash over what else decides a run, for its file name."""
    return hashlib.sha256(json.dumps(parts).encode()).hexdigest()[:8]


def ppl(rec: dict, g: dict, slice_name: str, path: Path, kv: str, ctx: int,
        cfg: dict) -> tuple[float, float]:
    """(bits per token, its standard error) from llama-perplexity's final estimate."""
    p = cfg["perplexity"]
    settings = ["-c", str(ctx), "-ctk", kv, "-ctv", kv, *p["args"]]
    k = key(rec["llama_cpp"]["commit"], settings, hashlib.sha256(path.read_bytes()).hexdigest())
    log = OUT / "ppl" / f"{tag(g)}.{slice_name}.c{ctx}.kv-{kv}.{k}.log"
    cmd = [str(BIN / f"llama-perplexity{EXE}"), "-m", str(weights.gguf_path(g["name"])),
           "-f", str(path), *settings]
    text = run_logged(cmd, log, "Final estimate")
    m = re.search(r"Final estimate: PPL = ([\d.]+) \+/- ([\d.]+)", text)
    value, err = float(m[1]), float(m[2])
    return math.log2(value), err / (value * math.log(2))


# --- Sampling, through llama.cpp's C API --------------------------------------------------------
# llama-completion can't sample a document from its start: the prompt would be token 0 alone
# (<|endoftext|>), and it stops as soon as the last prompt token is end-of-text. So this drives the
# pinned build's llama.dll through ctypes and samples in our own code, which also gives each
# token's cost. The structs mirror include/llama.h at the pinned commit (only the context params
# are written to; the model params are passed back as returned).

def llama_lib():
    import ctypes as C

    class ModelParams(C.Structure):
        _fields_ = [("devices", C.c_void_p), ("tensor_buft_overrides", C.c_void_p),
                    ("n_gpu_layers", C.c_int32), ("split_mode", C.c_int), ("load_mode", C.c_int),
                    ("lazy_mode", C.c_int), ("main_gpu", C.c_int32), ("tensor_split", C.c_void_p),
                    ("progress_callback", C.c_void_p), ("progress_callback_user_data", C.c_void_p),
                    ("kv_overrides", C.c_void_p), ("vocab_only", C.c_bool),
                    ("check_tensors", C.c_bool), ("use_extra_bufts", C.c_bool),
                    ("no_host", C.c_bool), ("no_alloc", C.c_bool), ("load_mtp", C.c_bool)]

    class ContextParams(C.Structure):
        _fields_ = [("n_ctx", C.c_uint32), ("n_batch", C.c_uint32), ("n_ubatch", C.c_uint32),
                    ("n_seq_max", C.c_uint32), ("n_rs_seq", C.c_uint32),
                    ("n_outputs_max", C.c_uint32), ("n_outputs_max_per_seq", C.c_uint32),
                    ("n_threads", C.c_int32), ("n_threads_batch", C.c_int32),
                    ("ctx_type", C.c_int), ("rope_scaling_type", C.c_int),
                    ("pooling_type", C.c_int), ("attention_type", C.c_int),
                    ("flash_attn_type", C.c_int),
                    ("rope_freq_base", C.c_float), ("rope_freq_scale", C.c_float),
                    ("yarn_ext_factor", C.c_float), ("yarn_attn_factor", C.c_float),
                    ("yarn_beta_fast", C.c_float), ("yarn_beta_slow", C.c_float),
                    ("yarn_orig_ctx", C.c_uint32), ("cb_eval", C.c_void_p),
                    ("cb_eval_user_data", C.c_void_p), ("type_k", C.c_int), ("type_v", C.c_int),
                    ("moe_cache_size", C.c_size_t), ("moe_cache_cpu_share", C.c_float),
                    ("abort_callback", C.c_void_p), ("abort_callback_data", C.c_void_p),
                    ("embeddings", C.c_bool), ("offload_kqv", C.c_bool), ("no_perf", C.c_bool),
                    ("op_offload", C.c_bool), ("swa_full", C.c_bool), ("kv_unified", C.c_bool),
                    ("samplers", C.c_void_p), ("n_samplers", C.c_size_t),
                    ("ctx_other", C.c_void_p)]

    class Batch(C.Structure):
        _fields_ = [("n_tokens", C.c_int32), ("token", C.POINTER(C.c_int32)),
                    ("embd", C.c_void_p), ("pos", C.c_void_p), ("n_seq_id", C.c_void_p),
                    ("seq_id", C.c_void_p), ("logits", C.c_void_p)]

    if sys.platform == "win32":
        os.add_dll_directory(str(BIN))
    lib = C.CDLL(str(BIN / ("llama.dll" if sys.platform == "win32" else "libllama.so")))
    sig = {
        "llama_backend_init": (None, []),
        "llama_log_set": (None, [C.c_void_p, C.c_void_p]),
        "llama_model_default_params": (ModelParams, []),
        "llama_context_default_params": (ContextParams, []),
        "llama_model_load_from_file": (C.c_void_p, [C.c_char_p, ModelParams]),
        "llama_init_from_model": (C.c_void_p, [C.c_void_p, ContextParams]),
        "llama_model_get_vocab": (C.c_void_p, [C.c_void_p]),
        "llama_vocab_n_tokens": (C.c_int32, [C.c_void_p]),
        "llama_batch_get_one": (Batch, [C.POINTER(C.c_int32), C.c_int32]),
        "llama_decode": (C.c_int32, [C.c_void_p, Batch]),
        "llama_get_logits_ith": (C.POINTER(C.c_float), [C.c_void_p, C.c_int32]),
        "llama_token_to_piece": (C.c_int32, [C.c_void_p, C.c_int32, C.c_char_p, C.c_int32,
                                             C.c_int32, C.c_bool]),
        "llama_free": (None, [C.c_void_p]),
        "llama_model_free": (None, [C.c_void_p]),
    }
    for name, (res, argtypes) in sig.items():
        fn = getattr(lib, name)
        fn.restype, fn.argtypes = res, argtypes
    # Quiet. The callback is kept on lib: ctypes frees it once nothing refers to it.
    lib.quiet = C.CFUNCTYPE(None, C.c_int, C.c_char_p, C.c_void_p)(lambda level, text, data: None)
    lib.llama_log_set(C.cast(lib.quiet, C.c_void_p), None)
    lib.llama_backend_init()
    return lib


GGML_TYPES = {"f16": 1, "q8_0": 8}
# Part of every sample's file name: bump it when sample() changes what it draws or records.
SAMPLER = 1


def sample(rec: dict, g: dict, seed: int, s: dict) -> tuple[str, list[float], bool]:
    """One random document from token 0: pure sampling at temperature 1 (softmax in f64, numpy's
    PCG64 seeded with `seed`), until end-of-text or s["tokens"], with KV cache s["kv"]. (text,
    bits per token with end-of-text's last if it ended, whether it ended)."""
    import ctypes as C

    import numpy as np

    k = key(rec["llama_cpp"]["commit"], SAMPLER)
    out = OUT / "samples" / f"{tag(g)}.n{s['tokens']}.kv-{s['kv']}.seed{seed}.{k}.json"
    if out.exists():
        d = json.loads(out.read_text(encoding="utf-8"))
        return d["text"], d["bits"], d["ended"]
    lib = llama_lib()
    model = lib.llama_model_load_from_file(str(weights.gguf_path(g["name"])).encode(),
                                           lib.llama_model_default_params())
    if not model:
        raise Failed(f"llama.cpp couldn't load {g['name']}")
    cp = lib.llama_context_default_params()
    cp.n_ctx = s["tokens"] + 1
    cp.flash_attn_type = 1  # enabled: needed for a quantized V cache
    cp.type_k = cp.type_v = GGML_TYPES[s["kv"]]
    ctx = lib.llama_init_from_model(model, cp)
    vocab = lib.llama_model_get_vocab(model)
    n_vocab = lib.llama_vocab_n_tokens(vocab)
    rng = np.random.Generator(np.random.PCG64(seed))
    token, pieces, bits = 0, [], []
    buf = C.create_string_buffer(256)
    for _ in range(s["tokens"]):
        t = (C.c_int32 * 1)(token)
        if lib.llama_decode(ctx, lib.llama_batch_get_one(t, 1)) != 0:
            raise Failed("llama_decode failed")
        logits = np.ctypeslib.as_array(lib.llama_get_logits_ith(ctx, -1), (n_vocab,))
        x = logits.astype(np.float64)
        p = np.exp(x - x.max())
        p /= p.sum()
        token = int(min(np.searchsorted(np.cumsum(p), rng.random(), side="right"), n_vocab - 1))
        bits.append(float(-np.log2(p[token])))
        if token == 0:
            break
        n = lib.llama_token_to_piece(vocab, token, buf, len(buf), 0, False)
        pieces.append(buf.raw[:n])
    lib.llama_free(ctx)
    lib.llama_model_free(model)
    text = b"".join(pieces).decode("utf-8", errors="replace")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps({"text": text, "bits": bits, "ended": token == 0}), encoding="utf-8")
    return text, bits, token == 0


def memory(g: dict, ctx: int) -> tuple[float, float]:
    """(weights, one Q8_0 KV slot at ctx), in MB: the GGUF's size, and K and V at 34 bytes per 32
    values for every layer."""
    from gguf import GGUFReader

    fields = GGUFReader(weights.gguf_path(g["name"])).fields
    get = lambda k: int(fields[f"llama.{k}"].contents())
    values = get("block_count") * ctx * get("attention.head_count_kv") * \
        (get("attention.key_length") + get("attention.value_length"))
    return weights.gguf_path(g["name"]).stat().st_size / 1e6, values * 34 / 32 / 1e6


# --- Commands -----------------------------------------------------------------------------------

def candidates(rec: dict, names: list[str]) -> list[dict]:
    todo = weights.plan(rec, names, force=False)
    if todo:
        weights.cmd_build(rec, argparse.Namespace(names=names, force=False))
    weights.ensure_llama_cpp(rec)
    weights.ensure_tools(rec)
    by_name = {g["name"]: g for g in rec["gguf"]}
    gs = [by_name[n] for n in names] if names else rec["gguf"]
    unpinned = [g["name"] for g in gs if not g.get("sha256")]
    if unpinned:
        raise Failed(f"pin these GGUFs' hashes in the record first: {', '.join(unpinned)}")
    return gs


def kv_types(g: dict, cfg: dict) -> list[str]:
    """The KV cache types to run a GGUF with: all of them for the quantized ones, the first (f16)
    alone for the f32 references, which only show what quantizing the weights costs."""
    kv = cfg["perplexity"]["kv"]
    return kv if "type" in g else kv[:1]


def other_ctx(cfg: dict, args) -> list[int]:
    """The contexts given with --ctx, other than the main one, in order."""
    return sorted(set(args.ctx) - {cfg["perplexity"]["ctx"]})


def cmd_ppl(rec, cfg, args) -> dict:
    """{(GGUF, ctx, KV, slice): (bits per token, error)}: at the main context with every KV type
    (kv_types), and at each context given with --ctx with the first KV type (f16) alone."""
    files = slices(cfg)
    p = cfg["perplexity"]
    runs = [(p["ctx"], None)] + [(c, p["kv"][0]) for c in other_ctx(cfg, args)]
    results = {}
    for g in candidates(rec, args.names):
        print(f"{g['name']}:")
        for ctx, only in runs:
            for kv in [only] if only else kv_types(g, cfg):
                for name, path in files.items():
                    bits, err = ppl(rec, g, name, path, kv, ctx, cfg)
                    results[g["name"], ctx, kv, name] = (bits, err)
                    print(f"  c{ctx:<5} {kv:5} {name:8} {bits:.4f} ± {err:.4f} bits/token")
    return results


def cmd_samples(rec, cfg, args) -> dict:
    """Every sample, printed and written to .cache/measure/samples.md. {GGUF name: [bits per
    sample]}."""
    out, costs = [], {}
    for g in candidates(rec, args.names):
        for seed in cfg["samples"]["seeds"]:
            text, bits, _ = sample(rec, g, seed, cfg["samples"])
            costs.setdefault(g["name"], []).append(sum(bits))
            out.append(f"## {g['name']}, seed {seed}: {len(bits)} tokens, {sum(bits):.0f} bits\n\n"
                       f"```\n{text.strip()}\n```\n")
    text = "\n".join(out)
    (OUT / "samples.md").write_text(text, encoding="utf-8")
    print(text)
    return costs


def cmd_documents(rec, cfg, args) -> dict:
    """Whole random documents, up to the cap: {GGUF name: [(tokens, bits, ended)]}. A summary
    per document goes to .cache/measure/documents.md (the texts are in samples/)."""
    d = cfg["documents"]
    out, docs = [], {}
    for g in candidates(rec, args.names):
        if "type" not in g:
            continue  # the f32 references aren't candidates
        for seed in d["seeds"]:
            text, bits, ended = sample(rec, g, seed, d)
            docs.setdefault(g["name"], []).append((len(bits), sum(bits), ended))
            line = (f"{g['name']}, seed {seed}: {len(bits)} tokens, {sum(bits):.0f} bits "
                    f"({sum(bits) / len(bits):.2f}/token), {'ended' if ended else 'hit the cap'}; "
                    f"starts {text[:80]!r}")
            out.append(line)
            print(line)
    (OUT / "documents.md").write_text("\n".join(f"- {l}" for l in out) + "\n", encoding="utf-8")
    return docs


def cmd_report(rec, cfg, args) -> None:
    results = cmd_ppl(rec, cfg, args)
    costs = cmd_samples(rec, cfg, args)
    docs = cmd_documents(rec, cfg, args) if "documents" in cfg else {}
    p = cfg["perplexity"]
    ctx = p["ctx"]
    names = list(dict.fromkeys(k[0] for k in results))
    slice_names = list(dict.fromkeys(k[3] for k in results))
    n_tokens = cfg["samples"]["tokens"]
    by_name = {g["name"]: g for g in rec["gguf"]}
    mean = lambda xs: sum(xs) / len(xs)
    lines = [f"Bits per token (log2 of llama-perplexity's PPL, context {ctx}); the mean is over "
             f"slices. Samples: bits for each random document's first {n_tokens} tokens "
             f"(KV {cfg['samples']['kv']}). Memory in MB: GGUF, one Q8_0 KV slot, their sum.", "",
             "| GGUF | KV | " + " | ".join(slice_names) + " | mean | samples | weights | KV | peak |",
             "|---|---|" + "---:|" * (len(slice_names) + 5)]
    for n in names:
        w, kv_mb = memory(by_name[n], ctx)
        kvs = kv_types(by_name[n], cfg)
        for kv in kvs:
            bits = [results[n, ctx, kv, s][0] for s in slice_names]
            last = kv == kvs[-1]
            mem = f"{w:.0f} | {kv_mb:.0f} | {w + kv_mb:.0f}" if last else " | | "
            smp = " ".join(f"{c:.0f}" for c in costs[n]) if last else ""
            lines.append(f"| {n} | {kv} | " + " | ".join(f"{b:.3f}" for b in bits) +
                         f" | **{mean(bits):.3f}** | {smp} | {mem} |")
    others = other_ctx(cfg, args)
    if others:
        kv = p["kv"][0]
        ctxs = sorted(others + [ctx])
        lines += ["", f"Bits per token by context (KV {kv}, mean over slices); at context c the "
                  "scored tokens see c/2 to c-1 tokens. Per slice in .cache/measure/ppl/.", "",
                  "| GGUF | " + " | ".join(str(c) for c in ctxs) + " |",
                  "|---|" + "---:|" * len(ctxs)]
        for n in names:
            lines.append(f"| {n} | " + " | ".join(
                f"{mean([results[n, c, kv, s][0] for s in slice_names]):.3f}" for c in ctxs) + " |")
    if docs:
        d = cfg["documents"]
        lines += ["", f"Random documents from token 0, temperature 1, up to {d['tokens']} tokens "
                  f"(KV {d['kv']}, {len(d['seeds'])} seeds): how many ended on their own, their "
                  "lengths, and bits per token over all their tokens.", "",
                  "| GGUF | ended | tokens (each) | bits/token |", "|---|---:|---|---:|"]
        for n, ds in docs.items():
            lines.append(f"| {n} | {sum(e for _, _, e in ds)}/{len(ds)} | "
                         + " ".join(str(t) for t, _, _ in ds)
                         + f" | {sum(b for _, b, _ in ds) / sum(t for t, _, _ in ds):.3f} |")
    report = "\n".join(lines) + "\n"
    (OUT / "report.md").write_text(report, encoding="utf-8")
    print(report)


def main() -> int:
    if Path(sys.prefix).resolve() != weights.VENV.resolve():
        try:
            weights.ensure_venv()
        except Failed as e:
            print(f"error: {e}", file=sys.stderr)
            return 1
        return subprocess.run([weights.VENV_PYTHON, __file__, *sys.argv[1:]]).returncode
    sys.stdout.reconfigure(line_buffering=True, encoding="utf-8")
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--edition", default="dev")
    p.add_argument("cmd", nargs="?", default="report", choices=["corpus", "ppl", "samples", "documents", "report"])
    p.add_argument("names", nargs="*", help="GGUFs from the record (default: all)")
    p.add_argument("--ctx", type=int, nargs="+", default=[], metavar="N",
                   help="bits per token at these contexts as well, f16 KV only (the main context, "
                        "from measure.toml, always runs)")
    args = p.parse_args()
    fn = {"corpus": cmd_corpus, "ppl": cmd_ppl, "samples": cmd_samples,
          "documents": cmd_documents, "report": cmd_report}[args.cmd]
    try:
        fn(weights.load(args.edition), config(), args)
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
