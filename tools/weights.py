#!/usr/bin/env python3
"""Fetch, build and check an edition's weights, as recorded in editions/<edition>.toml.

    python tools/weights.py fetch [--edition dev]    download the pinned sources, check hashes
    python tools/weights.py build [--edition dev]    run the recorded commands, check output hashes
    python tools/weights.py check [--edition dev]    re-hash everything in the cache
    python tools/weights.py compare A.gguf B.gguf    compare two GGUFs tensor by tensor

Everything goes in the git-ignored .cache/: hf/ (sources), weights/ (GGUFs), llama.cpp/ (the
pinned checkout, built by hand: see tools/README.md) and venv/ (the converter's Python).
Standard library only, except `compare`, which uses the `gguf` package from the venv.
"""

import argparse
import hashlib
import shlex
import shutil
import subprocess
import sys
import tomllib
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor, wait
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CACHE = ROOT / ".cache"
LLAMA_CPP = CACHE / "llama.cpp"
VENV_PYTHON = CACHE / "venv" / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
BIN = LLAMA_CPP / "build" / "bin"


def posix(path: Path) -> str:
    # Commands are split POSIX-style, so paths use forward slashes on every platform.
    return path.as_posix()


def load(edition: str) -> dict:
    with open(ROOT / "editions" / f"{edition}.toml", "rb") as f:
        return tomllib.load(f)


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def source_dir(key: str, src: dict) -> Path:
    # The last part is the repo's own name (SmolLM2-135M): the converter derives metadata
    # (general.basename, general.finetune, ...) from the directory name, so it reaches the GGUF.
    return CACHE / "hf" / f"{key}@{src['commit'][:7]}" / src["repo"].split("/")[-1]


def check_file(path: Path, expected: str) -> bool:
    actual = sha256(path)
    if not expected:
        print(f"  {path.name}: {actual}  (not pinned yet: add it to the record)")
        return True
    if actual != expected:
        print(f"  {path.name}: MISMATCH\n    expected {expected}\n    got      {actual}")
        return False
    print(f"  {path.name}: ok")
    return True


# Hugging Face's CDN sometimes throttles a connection (seen: ~35 KB/s), so large files come as
# small chunks over parallel connections: a slow connection only holds back one chunk. Each chunk
# is a file in <name>.chunks/, so an interrupted download resumes.
WORKERS = 8
CHUNK = 8 << 20
PARALLEL_MIN = 16 << 20
TIMEOUT = 30  # seconds without data before a connection is retried
RETRIES = 5


def total_size(url: str) -> tuple[int, bool]:
    """(size, whether range requests work), from a one-byte range request."""
    with urllib.request.urlopen(urllib.request.Request(url, headers={"Range": "bytes=0-0"})) as r:
        if r.status == 206:
            return int(r.headers["Content-Range"].rsplit("/", 1)[1]), True
        return int(r.headers.get("Content-Length") or 0), False


def fetch_range(url: str, path: Path, start: int, end: int) -> None:
    """Bytes start..end (inclusive) into path, resuming from what's already there; a stalled
    connection times out and the range is retried from where it stopped."""
    want = end - start + 1
    for attempt in range(RETRIES):
        have = path.stat().st_size if path.exists() else 0
        if have > want:
            path.unlink()
            have = 0
        if have == want:
            return
        req = urllib.request.Request(url, headers={"Range": f"bytes={start + have}-{end}"})
        try:
            with urllib.request.urlopen(req, timeout=TIMEOUT) as r, open(path, "ab") as f:
                if r.status != 206:
                    raise OSError(f"{url}: range request not honoured")
                while chunk := r.read(1 << 16):
                    f.write(chunk)
        except (TimeoutError, urllib.error.URLError, ConnectionError):
            if attempt == RETRIES - 1:
                raise
    if path.stat().st_size != want:
        raise OSError(f"{path}: incomplete")


def download(url: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    size, ranges = total_size(url)
    if not ranges or size < PARALLEL_MIN:
        part = dest.with_name(dest.name + ".part")
        with urllib.request.urlopen(url, timeout=TIMEOUT) as r, open(part, "wb") as f:
            shutil.copyfileobj(r, f, 1 << 20)
        part.replace(dest)
        return
    chunks_dir = dest.with_name(dest.name + ".chunks")
    chunks_dir.mkdir(exist_ok=True)
    chunks = [(chunks_dir / f"{i:05d}", start, min(size, start + CHUNK) - 1)
              for i, start in enumerate(range(0, size, CHUNK))]
    with ThreadPoolExecutor(WORKERS) as pool:
        jobs = [pool.submit(fetch_range, url, *c) for c in chunks]
        while not all(j.done() for j in jobs):
            done = sum(p.stat().st_size for p, _, _ in chunks if p.exists())
            print(f"\r  {dest.name}: {done >> 20}/{size >> 20} MB", end="", flush=True)
            wait(jobs, timeout=1)
        print()
        for j in jobs:
            j.result()  # re-raise a failed chunk
    part = dest.with_name(dest.name + ".part")
    with open(part, "wb") as f:
        for p, _, _ in chunks:
            with open(p, "rb") as g:
                shutil.copyfileobj(g, f, 1 << 20)
    part.replace(dest)
    shutil.rmtree(chunks_dir)


def cmd_fetch(rec: dict, args) -> bool:
    ok = True
    for key, src in rec["sources"].items():
        print(f"{key}: {src['repo']} @ {src['commit'][:7]}")
        d = source_dir(key, src)
        for name, expected in src["files"].items():
            path = d / name
            if not path.exists():
                download(f"https://huggingface.co/{src['repo']}/resolve/{src['commit']}/{name}", path)
            ok &= check_file(path, expected)
    return ok


def check_llama_cpp(rec: dict) -> bool:
    want = rec["llama_cpp"]["commit"]
    try:
        have = subprocess.run(["git", "-C", str(LLAMA_CPP), "rev-parse", "HEAD"],
                              capture_output=True, text=True, check=True).stdout.strip()
    except (subprocess.CalledProcessError, FileNotFoundError):
        print(f"No llama.cpp checkout at {LLAMA_CPP}: see tools/README.md.")
        return False
    if have != want:
        print(f"llama.cpp is at {have}, the record wants {want} ({rec['llama_cpp']['tag']}).")
        return False
    return True


def cmd_build(rec: dict, args) -> bool:
    if not check_llama_cpp(rec):
        return False
    out_dir = CACHE / "weights"
    out_dir.mkdir(parents=True, exist_ok=True)
    ok = True
    for g in rec["gguf"]:
        if args.only and g["name"] not in args.only:
            continue
        out = out_dir / f"{g['name']}.gguf"
        if g["from"] in rec["sources"]:
            key = g["from"]
            cmd = rec["commands"]["convert"].format(
                python=posix(VENV_PYTHON), llama_cpp=posix(LLAMA_CPP),
                src=posix(source_dir(key, rec["sources"][key])), name=g["model_name"], out=posix(out))
        else:
            cmd = rec["commands"]["quantize"].format(
                bin=posix(BIN), **{"in": posix(out_dir / f"{g['from']}.gguf")}, out=posix(out),
                type=g["type"])
        if out.exists() and not args.force:
            print(f"{g['name']}: exists (--force to rebuild)")
        else:
            print(f"{g['name']}: {cmd}")
            log = out.with_suffix(".log")
            with open(log, "w", encoding="utf-8") as f:
                r = subprocess.run(shlex.split(cmd, posix=True), stdout=f, stderr=subprocess.STDOUT)
            if r.returncode != 0:
                print(f"  failed, see {log}")
                return False
        print(f"  size {out.stat().st_size}")
        ok &= check_file(out, g.get("sha256", ""))
    return ok


def cmd_check(rec: dict, args) -> bool:
    ok = True
    for key, src in rec["sources"].items():
        d = source_dir(key, src)
        for name, expected in src["files"].items():
            path = d / name
            if path.exists():
                ok &= check_file(path, expected)
            else:
                print(f"  {key}/{name}: missing")
    for g in rec["gguf"]:
        path = CACHE / "weights" / f"{g['name']}.gguf"
        if path.exists():
            ok &= check_file(path, g.get("sha256", ""))
        else:
            print(f"  {path.name}: missing")
    return ok


def cmd_compare(rec, args) -> bool:
    from gguf import GGUFReader  # from the venv: llama.cpp's own gguf-py

    a, b = GGUFReader(args.a), GGUFReader(args.b)
    ta = {t.name: t for t in a.tensors}
    tb = {t.name: t for t in b.tensors}
    ok = ta.keys() == tb.keys()
    if not ok:
        print("tensor names differ:", sorted(ta.keys() ^ tb.keys()))
    same = 0
    for name in sorted(ta.keys() & tb.keys()):
        x, y = ta[name], tb[name]
        if x.tensor_type != y.tensor_type or list(x.shape) != list(y.shape):
            print(f"  {name}: {x.tensor_type.name} {list(x.shape)} vs {y.tensor_type.name} {list(y.shape)}")
            ok = False
        elif x.data.tobytes() != y.data.tobytes():
            print(f"  {name}: data differs")
            ok = False
        else:
            same += 1
    print(f"{same}/{len(ta)} tensors identical")
    fa = {f.name for f in a.fields.values()}
    fb = {f.name for f in b.fields.values()}
    if fa != fb:
        print("metadata keys only in A:", sorted(fa - fb))
        print("metadata keys only in B:", sorted(fb - fa))
    return ok


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    for name in ("fetch", "build", "check"):
        s = sub.add_parser(name)
        s.add_argument("--edition", default="dev")
        if name == "build":
            s.add_argument("--force", action="store_true", help="rebuild outputs that exist")
            s.add_argument("only", nargs="*", help="output names (default: all)")
    s = sub.add_parser("compare")
    s.add_argument("a")
    s.add_argument("b")
    args = p.parse_args()
    rec = load(args.edition) if args.cmd != "compare" else None
    fn = {"fetch": cmd_fetch, "build": cmd_build, "check": cmd_check, "compare": cmd_compare}[args.cmd]
    return 0 if fn(rec, args) else 1


if __name__ == "__main__":
    sys.exit(main())
