#!/usr/bin/env python3
"""Build, fetch and check an edition's weights, as recorded in editions/<edition>.toml.

    python tools/weights.py build [NAME...]          build what's missing or stale (default: all)
    python tools/weights.py fetch                    download the pinned sources only
    python tools/weights.py check                    re-hash everything in the cache
    python tools/weights.py compare A.gguf B.gguf    compare two GGUFs tensor by tensor

`build` is lazy: it works out which GGUFs are missing, don't match their pinned hash, or have an
input that was just rebuilt, and only then sets up what those need: the llama.cpp checkout at the
pinned commit, the converter's venv, the compiled tools, the sources. Up to date means a no-op.
NAME is a GGUF from the record; its inputs come along. All commands take --edition (default dev).

Everything goes in the git-ignored .cache/: hf/ (sources), weights/ (GGUFs), llama.cpp/ (the
pinned checkout and its build), venv/ (the converter's Python, CMake and Ninja) and stamps/.
Needs git, uv and a C/C++ compiler (on Windows: Visual Studio with MSVC, found with vswhere).
Standard library only, except `compare`, which runs itself in the venv.
"""

import argparse
import hashlib
import os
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
VENV = CACHE / "venv"
VENV_BIN = VENV / ("Scripts" if sys.platform == "win32" else "bin")
VENV_PYTHON = VENV_BIN / ("python.exe" if sys.platform == "win32" else "python")
BUILD = LLAMA_CPP / "build"
BIN = BUILD / "bin"
STAMPS = CACHE / "stamps"
EXE = ".exe" if sys.platform == "win32" else ""

# The llama.cpp tools: llama-quantize makes the GGUFs; llama-perplexity and llama-completion are
# for Phase 0.5's measurements.
TOOLS = ["llama-quantize", "llama-perplexity", "llama-completion"]
CMAKE_OPTIONS = ["-DCMAKE_BUILD_TYPE=Release", "-DLLAMA_OPENSSL=OFF", "-DLLAMA_BUILD_TESTS=OFF",
                 "-DLLAMA_BUILD_SERVER=OFF", "-DLLAMA_BUILD_EXAMPLES=OFF", "-DLLAMA_BUILD_APP=OFF"]


class Failed(Exception):
    pass


def posix(path: Path) -> str:
    # Commands are split POSIX-style, so paths use forward slashes on every platform.
    return path.as_posix()


def load(edition: str) -> dict:
    with open(ROOT / "editions" / f"{edition}.toml", "rb") as f:
        return tomllib.load(f)


def run(cmd: list[str], log: Path | None = None, **kw) -> None:
    print("  $ " + " ".join(shlex.quote(str(c)) for c in cmd))
    if log:
        with open(log, "w", encoding="utf-8") as f:
            r = subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT, **kw)
    else:
        r = subprocess.run(cmd, **kw)
    if r.returncode != 0:
        raise Failed(f"failed ({r.returncode})" + (f", see {log}" if log else ""))


# --- Hashes -------------------------------------------------------------------------------------
# Every check re-hashes the bytes: ~2 s for all of dev's GGUFs, too little to be worth a cache.

def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def check_file(path: Path, expected: str, quiet: bool = False) -> bool:
    actual = sha256(path)
    if not expected:
        print(f"  {path.name}: {actual}  (not pinned yet: add it to the record)")
        return True
    if actual != expected:
        print(f"  {path.name}: MISMATCH\n    expected {expected}\n    got      {actual}")
        return False
    if not quiet:
        print(f"  {path.name}: ok")
    return True


# --- Downloads ----------------------------------------------------------------------------------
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


# --- Sources ------------------------------------------------------------------------------------

def source_dir(key: str, src: dict) -> Path:
    # The last part is the repo's own name (SmolLM2-135M): the converter derives metadata
    # (general.basename, general.finetune, ...) from the directory name, so it reaches the GGUF.
    return CACHE / "hf" / f"{key}@{src['commit'][:7]}" / src["repo"].split("/")[-1]


def fetch_source(key: str, src: dict) -> None:
    """Download what's missing of one source and check every file's hash."""
    print(f"{key}: {src['repo']} @ {src['commit'][:7]}")
    d = source_dir(key, src)
    ok = True
    for name, expected in src["files"].items():
        path = d / name
        if not path.exists():
            download(f"https://huggingface.co/{src['repo']}/resolve/{src['commit']}/{name}", path)
        ok &= check_file(path, expected, quiet=True)
    if not ok:
        raise Failed(f"{key}: hash mismatch")
    print("  all files ok")


# --- Toolchain (lazy, each step stamped) --------------------------------------------------------

def stamp_ok(name: str, key: str) -> bool:
    p = STAMPS / name
    return p.exists() and p.read_text() == key


def stamp(name: str, key: str) -> None:
    STAMPS.mkdir(parents=True, exist_ok=True)
    (STAMPS / name).write_text(key)


def git_head() -> str | None:
    r = subprocess.run(["git", "-C", str(LLAMA_CPP), "rev-parse", "HEAD"],
                       capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else None


def ensure_llama_cpp(rec: dict) -> None:
    lc = rec["llama_cpp"]
    if git_head() == lc["commit"]:
        return
    print(f"llama.cpp {lc['tag']}:")
    if not (LLAMA_CPP / ".git").exists():
        run(["git", "clone", "--depth", "1", "--branch", lc["tag"], lc["repo"], str(LLAMA_CPP)])
    else:
        run(["git", "-C", str(LLAMA_CPP), "fetch", "--depth", "1", "origin", "tag", lc["tag"]])
        run(["git", "-C", str(LLAMA_CPP), "checkout", "--detach", lc["tag"]])
    if git_head() != lc["commit"]:
        raise Failed(f"llama.cpp {lc['tag']} is {git_head()}, the record wants {lc['commit']}")


def ensure_venv(rec: dict) -> None:
    """The converter's Python packages (from the pinned checkout's own requirements and gguf-py),
    plus CMake and Ninja for building the tools."""
    key = rec["llama_cpp"]["commit"]
    if VENV_PYTHON.exists() and stamp_ok("venv", key):
        return
    if not shutil.which("uv"):
        raise Failed("uv not found: https://docs.astral.sh/uv/")
    print("venv:")
    if not VENV_PYTHON.exists():
        run(["uv", "venv", str(VENV)])
    req = LLAMA_CPP / "requirements" / "requirements-convert_hf_to_gguf.txt"
    run(["uv", "pip", "install", "-r", str(req), str(LLAMA_CPP / "gguf-py"), "cmake", "ninja"],
        env={**os.environ, "VIRTUAL_ENV": str(VENV)})
    stamp("venv", key)


def msvc_env() -> list[str]:
    """On Windows, a prefix that runs a command inside Visual Studio's x64 developer environment,
    unless a compiler is already on PATH. Picks the newest MSVC that has a compiler (a partial
    install can leave an empty newer version, which VsDevCmd would pick by default)."""
    if sys.platform != "win32" or shutil.which("cl"):
        return []
    vswhere = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / \
        "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
    if not vswhere.exists():
        raise Failed("Visual Studio not found (no vswhere.exe); install it with the C++ workload")
    paths = subprocess.run([str(vswhere), "-all", "-products", "*", "-property", "installationPath"],
                           capture_output=True, text=True).stdout.split("\n")
    for vs in (Path(p.strip()) for p in paths if p.strip()):
        versions = sorted((v for v in (vs / "VC" / "Tools" / "MSVC").glob("*")
                           if (v / "bin" / "Hostx64" / "x64" / "cl.exe").exists()),
                          key=lambda v: [int(x) for x in v.name.split(".")], reverse=True)
        devcmd = vs / "Common7" / "Tools" / "VsDevCmd.bat"
        if versions and devcmd.exists():
            ver = ".".join(versions[0].name.split(".")[:2])
            return ["cmd", "/c", "call", str(devcmd), "-arch=x64", "-host_arch=x64",
                    f"-vcvars_ver={ver}", ">nul", "&&"]
    raise Failed("no MSVC compiler found in Visual Studio; install the C++ workload")


def ensure_tools(rec: dict) -> None:
    key = rec["llama_cpp"]["commit"] + " " + " ".join(CMAKE_OPTIONS + TOOLS)
    if all((BIN / f"{t}{EXE}").exists() for t in TOOLS) and stamp_ok("tools", key):
        return
    print("llama.cpp tools:")
    prefix = msvc_env()
    env = {**os.environ, "PATH": str(VENV_BIN) + os.pathsep + os.environ["PATH"]}
    run(prefix + ["cmake", "-S", str(LLAMA_CPP), "-B", str(BUILD), "-G", "Ninja", *CMAKE_OPTIONS],
        log=CACHE / "llama-configure.log", env=env)
    run(prefix + ["cmake", "--build", str(BUILD), "--target", *TOOLS],
        log=CACHE / "llama-build.log", env=env)
    stamp("tools", key)


# --- GGUFs --------------------------------------------------------------------------------------

def gguf_path(name: str) -> Path:
    return CACHE / "weights" / f"{name}.gguf"


def plan(rec: dict, names: list[str], force: bool) -> list[dict]:
    """The GGUFs to (re)build, in order: the requested ones and their inputs, keeping only those
    that are missing, don't match their pinned hash, or have an input being rebuilt."""
    by_name = {g["name"]: g for g in rec["gguf"]}
    unknown = [n for n in names if n not in by_name]
    if unknown:
        raise Failed(f"not in the record: {', '.join(unknown)} (have: {', '.join(by_name)})")
    wanted: set[str] = set()

    def want(n: str) -> None:
        wanted.add(n)
        if by_name[n]["from"] in by_name:
            want(by_name[n]["from"])

    for n in names or by_name:
        want(n)
    stale: set[str] = set()
    for g in rec["gguf"]:  # record order is build order
        if g["name"] not in wanted:
            continue
        out = gguf_path(g["name"])
        if (force or g["from"] in stale or not out.exists()
                or (g.get("sha256") and sha256(out) != g["sha256"])):
            stale.add(g["name"])
    return [g for g in rec["gguf"] if g["name"] in stale]


def build_one(rec: dict, g: dict) -> None:
    out = gguf_path(g["name"])
    out.parent.mkdir(parents=True, exist_ok=True)
    if g["from"] in rec["sources"]:
        key = g["from"]
        cmd = rec["commands"]["convert"].format(
            python=posix(VENV_PYTHON), llama_cpp=posix(LLAMA_CPP),
            src=posix(source_dir(key, rec["sources"][key])), name=g["model_name"], out=posix(out))
    else:
        cmd = rec["commands"]["quantize"].format(
            bin=posix(BIN), **{"in": posix(gguf_path(g["from"]))}, out=posix(out), type=g["type"])
    print(f"{g['name']}:")
    tmp = out.with_name(out.name + ".tmp")
    args = shlex.split(cmd.replace(posix(out), posix(tmp)), posix=True)
    run(args, log=out.with_suffix(".log"))
    tmp.replace(out)  # a failed or interrupted build never leaves a file that looks done
    if not check_file(out, g.get("sha256", "")):
        raise Failed(f"{g['name']}: the build doesn't reproduce the pinned hash")


def cmd_build(rec: dict, args) -> None:
    todo = plan(rec, args.names, args.force)
    if not todo:
        print("up to date")
        return
    print("to build: " + ", ".join(g["name"] for g in todo))
    ensure_llama_cpp(rec)
    ensure_venv(rec)
    if any(g["from"] not in rec["sources"] for g in todo):
        ensure_tools(rec)
    for key in dict.fromkeys(g["from"] for g in todo if g["from"] in rec["sources"]):
        fetch_source(key, rec["sources"][key])
    for g in todo:
        build_one(rec, g)


def cmd_fetch(rec: dict, args) -> None:
    for key, src in rec["sources"].items():
        fetch_source(key, src)


def cmd_check(rec: dict, args) -> None:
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
        path = gguf_path(g["name"])
        if path.exists():
            ok &= check_file(path, g.get("sha256", ""))
        else:
            print(f"  {path.name}: missing")
    if not ok:
        raise Failed("hash mismatch")


def cmd_compare(rec, args) -> None:
    try:
        from gguf import GGUFReader  # llama.cpp's own gguf-py
    except ImportError:
        if not VENV_PYTHON.exists() or Path(sys.executable).resolve() == VENV_PYTHON.resolve():
            raise Failed("no gguf package: run `build` first, to set up the venv")
        os.execv(VENV_PYTHON, [str(VENV_PYTHON), *sys.argv])  # rerun in the venv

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
    if not ok:
        raise Failed("tensors differ")


def main() -> int:
    sys.stdout.reconfigure(line_buffering=True)  # keep our lines in order with subprocess output
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    for name in ("build", "fetch", "check"):
        s = sub.add_parser(name)
        s.add_argument("--edition", default="dev")
        if name == "build":
            s.add_argument("--force", action="store_true", help="rebuild even if up to date")
            s.add_argument("names", nargs="*", help="GGUFs to build, with their inputs (default: all)")
    s = sub.add_parser("compare")
    s.add_argument("a")
    s.add_argument("b")
    args = p.parse_args()
    rec = load(args.edition) if args.cmd != "compare" else None
    fn = {"build": cmd_build, "fetch": cmd_fetch, "check": cmd_check, "compare": cmd_compare}[args.cmd]
    try:
        fn(rec, args)
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
