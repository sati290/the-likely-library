#!/usr/bin/env python3
"""Build, fetch and check an edition's weights, as recorded in editions/<edition>.toml.

    python tools/weights.py build [NAME...]          build what's missing or stale (default: all)
    python tools/weights.py fetch                    download the pinned sources only
    python tools/weights.py check                    re-hash everything in the cache
    python tools/weights.py compare A.gguf B.gguf    compare two GGUFs tensor by tensor
    python tools/weights.py download [NAME...]       the published GGUFs, from public R2
    python tools/weights.py upload                   publish dev to R2 (GGUFs, licenses, sources)

A candidate or frozen edition is made whole, weights and engine, by tools/edition.py cut.

`build` is lazy: it works out which GGUFs are missing, don't match their pinned hash, or have an
input that was just rebuilt, and only then sets up what those need: the llama.cpp checkout at the
pinned commit, the compiled tools, the sources. Up to date means a no-op.
NAME is a GGUF from the record; its inputs come along. All commands take --edition (default dev).

Everything goes in the git-ignored .cache/: hf/ (sources), weights/ (GGUFs), llama.cpp/ (the
pinned checkout and its build) and stamps/. The Python environment (the converter's packages,
CMake, Ninja) is the uv project in tools/, locked in tools/uv.lock and synced into tools/.venv.
Needs git, uv and a C/C++ compiler (on Windows: Visual Studio with MSVC, found with vswhere).
Run it with any Python: it syncs tools/.venv (`uv sync --locked`) and reruns itself there.
Sources are downloaded with huggingface_hub (with Xet), into pinned-commit directories.

`download` and `check` need only the standard library, so they skip the venv. R2's addresses and
keys aren't in the repo: they come from the environment or the git-ignored .env at the root
(LIKELY_R2_URL; for `upload`, CLOUDFLARE_ACCOUNT_ID, R2_ACCESS_KEY_ID, R2_SECRET_ACCESS_KEY).
"""

import argparse
import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tomllib
import urllib.request
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parent.parent
CACHE = ROOT / ".cache"
LLAMA_CPP = CACHE / "llama.cpp"
TOOLS_DIR = ROOT / "tools"
VENV = TOOLS_DIR / ".venv"
VENV_BIN = VENV / ("Scripts" if sys.platform == "win32" else "bin")
VENV_PYTHON = VENV_BIN / ("python.exe" if sys.platform == "win32" else "python")
BUILD = LLAMA_CPP / "build"
BIN = BUILD / "bin"
STAMPS = CACHE / "stamps"
EXE = ".exe" if sys.platform == "win32" else ""

# The llama.cpp tools: llama-quantize makes the GGUFs; llama-perplexity is for measure.py, which
# also samples through the shared library they're both built on (llama.dll / libllama.so).
TOOLS = ["llama-quantize", "llama-perplexity"]

# R2 (docs/architecture.md#contracts; buckets set up by tools/cloudflare.py). Keys are
# hash-named, in buckets locked against overwrites and deletes.
PUBLIC_BUCKET = "likely-editions"  # <edition>/<sha256>.gguf and .LICENSE
PRIVATE_BUCKET = "likely-sources"  # <sha256>: every file of a published GGUF's source
LICENSES = {"Apache-2.0": ROOT / "LICENSE-APACHE"}  # by the sources' SPDX `license`
USER_AGENT = "likely-library-tools"
REPO = "https://github.com/sati290/the-likely-library"  # named in each object's metadata
CMAKE_OPTIONS = ["-DCMAKE_BUILD_TYPE=Release", "-DLLAMA_OPENSSL=OFF", "-DLLAMA_BUILD_TESTS=OFF",
                 "-DLLAMA_BUILD_SERVER=OFF", "-DLLAMA_BUILD_EXAMPLES=OFF", "-DLLAMA_BUILD_APP=OFF"]


class Failed(Exception):
    pass


def posix(path: Path) -> str:
    # Commands are split POSIX-style, so paths use forward slashes on every platform.
    return path.as_posix()


def record_path(edition: str) -> Path:
    return ROOT / "editions" / f"{edition}.toml"


def load(edition: str) -> dict:
    with open(record_path(edition), "rb") as f:
        return tomllib.load(f)


def config(name: str) -> str:
    """A setting from the environment, else from the git-ignored .env at the root (KEY=value lines,
    # comments). For what shouldn't be in the repo: R2's URL and keys."""
    if os.environ.get(name):
        return os.environ[name]
    env = ROOT / ".env"
    if env.exists():
        for line in env.read_text(encoding="utf-8").splitlines():
            key, sep, value = line.partition("=")
            if sep and key.strip() == name:
                return value.strip().strip("'\"")
    raise Failed(f"{name} not set: put it in the environment or in .env (tools/README.md, *R2*)")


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
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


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


# --- Sources ------------------------------------------------------------------------------------

def source_dir(key: str, src: dict) -> Path:
    return CACHE / "hf" / f"{key}@{src['commit'][:7]}"


def source_files(key: str, src: dict):
    """(name, path, pinned hash) for each file of a source."""
    d = source_dir(key, src)
    for name, expected in src["files"].items():
        yield name, d / name, expected


def fetch_source(key: str, src: dict) -> None:
    """Download the files of one source that are missing or don't match their pinned hash, then
    check those (and print the hash of any not pinned yet)."""
    print(f"{key}: {src['repo']} @ {src['commit'][:7]}")
    files = list(source_files(key, src))
    bad = [name for name, path, expected in files
           if not path.exists() or (expected and sha256(path) != expected)]
    if bad:
        from huggingface_hub import snapshot_download

        print(f"  downloading {', '.join(bad)}")
        snapshot_download(src["repo"], revision=src["commit"], allow_patterns=bad,
                          local_dir=source_dir(key, src), force_download=True)
    ok = all([check_file(path, expected, quiet=True)
              for name, path, expected in files if name in bad or not expected])
    if not ok:
        raise Failed(f"{key}: hash mismatch after downloading (the pinned commit's file differs?)")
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


def ensure_venv() -> None:
    """tools/.venv, synced to tools/uv.lock: quick when it already is."""
    if not shutil.which("uv"):
        raise Failed("uv not found: https://docs.astral.sh/uv/")
    r = subprocess.run(["uv", "sync", "--locked", "--quiet", "--project", str(TOOLS_DIR)])
    if r.returncode != 0:
        raise Failed("uv sync failed")


def rerun_in_venv(script: str) -> int | None:
    """Started outside tools/.venv: sync it, run `script` there with the same arguments and return
    its exit code. Inside it already: None, to carry on."""
    if Path(sys.prefix).resolve() == VENV.resolve():
        return None
    try:
        ensure_venv()
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return subprocess.run([VENV_PYTHON, script, *sys.argv[1:]]).returncode


def build_env() -> dict[str, str]:
    """The environment to build llama.cpp's tools in: the venv's CMake and Ninja first on PATH
    and, on Windows without a compiler on PATH, Visual Studio's x64 developer environment."""
    env = msvc_env() if sys.platform == "win32" and not shutil.which("cl") else dict(os.environ)
    path = next((k for k in env if k.upper() == "PATH"), "PATH")  # Windows spells it Path
    env[path] = str(VENV_BIN) + os.pathsep + env.get(path, "")
    return env


def msvc_env() -> dict[str, str]:
    """Visual Studio's x64 developer environment, captured once from VsDevCmd. Picks the newest
    MSVC that has a compiler (a partial install can leave an empty newer version, which VsDevCmd
    would pick by default)."""
    vswhere = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / \
        "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
    if not vswhere.exists():
        raise Failed("Visual Studio not found (no vswhere.exe); install it with the C++ workload")
    paths = subprocess.run([str(vswhere), "-all", "-products", "*", "-property", "installationPath"],
                           capture_output=True, text=True).stdout.split("\n")
    for vs in (Path(p.strip()) for p in paths if p.strip()):
        versions = sorted((v for v in (vs / "VC" / "Tools" / "MSVC").glob("*")
                           if re.fullmatch(r"\d+(\.\d+)*", v.name)
                           and (v / "bin" / "Hostx64" / "x64" / "cl.exe").exists()),
                          key=lambda v: [int(x) for x in v.name.split(".")], reverse=True)
        devcmd = vs / "Common7" / "Tools" / "VsDevCmd.bat"
        if versions and devcmd.exists():
            ver = ".".join(versions[0].name.split(".")[:2])
            r = subprocess.run(["cmd", "/c", "call", str(devcmd), "-arch=x64", "-host_arch=x64",
                                f"-vcvars_ver={ver}", ">nul", "&&", "set"],
                               capture_output=True, text=True)
            if r.returncode != 0:
                raise Failed(f"VsDevCmd failed: {r.stderr.strip()}")
            return dict(line.split("=", 1) for line in r.stdout.splitlines() if "=" in line)
    raise Failed("no MSVC compiler found in Visual Studio; install the C++ workload")


def ensure_tools(rec: dict) -> None:
    key = rec["llama_cpp"]["commit"] + " " + " ".join(CMAKE_OPTIONS + TOOLS)
    if all((BIN / f"{t}{EXE}").exists() for t in TOOLS) and stamp_ok("tools", key):
        return
    print("llama.cpp tools:")
    env = build_env()
    cmake = str(VENV_BIN / f"cmake{EXE}")
    # --fresh: CMake caches tool paths (Ninja, the compiler), which go stale when the venv or
    # MSVC changes. Configuring only happens when the stamp is out of date, so start clean.
    run([cmake, "--fresh", "-S", str(LLAMA_CPP), "-B", str(BUILD), "-G", "Ninja", *CMAKE_OPTIONS],
        log=CACHE / "llama-configure.log", env=env)
    run([cmake, "--build", str(BUILD), "--target", *TOOLS],
        log=CACHE / "llama-build.log", env=env)
    stamp("tools", key)


# --- GGUFs --------------------------------------------------------------------------------------

# The metadata the converter guesses from the source directory's name (gguf-py's Metadata,
# "Directory Folder Name Fallback Heuristics"): always given explicitly, so the cache layout can't
# reach the GGUF. A null clears a guess.
DIR_DERIVED = ["general.name", "general.organization", "general.basename", "general.finetune",
               "general.version", "general.size_label"]


def gguf_path(name: str) -> Path:
    return CACHE / "weights" / f"{name}.gguf"


def plan(rec: dict, names: list[str], force: bool) -> list[dict]:
    """The GGUFs to (re)build, in record (build) order. A requested GGUF is rebuilt if forced,
    missing, or not matching its pinned hash (unpinned: if its input is rebuilt). Its input only
    comes in when it is rebuilt, and is itself rebuilt only if missing or mismatched."""
    by_name = {g["name"]: g for g in rec["gguf"]}
    unknown = [n for n in names if n not in by_name]
    if unknown:
        raise Failed(f"not in the record: {', '.join(unknown)} (have: {', '.join(by_name)})")
    forced = set(names or by_name) if force else set()
    stale: dict[str, bool] = {}

    def is_stale(n: str) -> bool:
        if n not in stale:
            g = by_name[n]
            has_input = g["from"] in by_name
            out = gguf_path(n)
            if n in forced or not out.exists():
                stale[n] = True
            elif g.get("sha256"):
                stale[n] = sha256(out) != g["sha256"]
            else:
                stale[n] = has_input and is_stale(g["from"])
            if stale[n] and has_input:
                is_stale(g["from"])  # needed to build it: rebuilt too if missing or mismatched
        return stale[n]

    for n in names or by_name:
        is_stale(n)
    return [g for g in rec["gguf"] if stale.get(g["name"])]


def build_one(rec: dict, g: dict) -> None:
    out = gguf_path(g["name"])
    out.parent.mkdir(parents=True, exist_ok=True)
    tmp = out.with_name(out.name + ".tmp")
    if g["from"] in rec["sources"]:
        src = rec["sources"][g["from"]]
        if "metadata" not in src:
            raise Failed(f"sources.{g['from']} has no metadata table (see the record's [commands])")
        metadata = out.with_suffix(".metadata.json")
        metadata.write_text(json.dumps({k: None for k in DIR_DERIVED} | src["metadata"], indent=2))
        cmd = rec["commands"]["convert"].format(
            python=posix(VENV_PYTHON), llama_cpp=posix(LLAMA_CPP),
            src=posix(source_dir(g["from"], src)), metadata=posix(metadata), out=posix(tmp))
    else:
        cmd = rec["commands"]["quantize"].format(
            bin=posix(BIN), **{"in": posix(gguf_path(g["from"]))}, out=posix(tmp), type=g["type"])
    print(f"{g['name']}:")
    run(shlex.split(cmd, posix=True), log=out.with_suffix(".log"))
    tmp.replace(out)  # a failed or interrupted build never leaves a file that looks done
    if not check_file(out, g.get("sha256", "")):
        raise Failed(f"{g['name']}: the build doesn't reproduce the pinned hash")


def cmd_build(rec: dict, args) -> None:
    build(rec, args.names, args.force)


def build(rec: dict, names: list[str], force: bool = False) -> None:
    todo = plan(rec, names, force)
    if not todo:
        print("up to date")
        return
    print("to build: " + ", ".join(g["name"] for g in todo))
    ensure_llama_cpp(rec)
    if any(g["from"] not in rec["sources"] for g in todo):
        ensure_tools(rec)
    for key in dict.fromkeys(g["from"] for g in todo if g["from"] in rec["sources"]):
        fetch_source(key, rec["sources"][key])
    for g in todo:
        build_one(rec, g)


def cmd_fetch(rec: dict, args) -> None:
    fetch(rec)


def fetch(rec: dict) -> None:
    for key, src in rec["sources"].items():
        fetch_source(key, src)


def cmd_check(rec: dict, args) -> None:
    ok = True
    for key, src in rec["sources"].items():
        for name, path, expected in source_files(key, src):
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


# --- R2 -----------------------------------------------------------------------------------------

def published(rec: dict, names: list[str], edition: str) -> list[dict]:
    """The published GGUFs (all, or those named)."""
    pub = {g["name"]: g for g in rec["gguf"] if g.get("publish")}
    unknown = [n for n in names if n not in pub]
    if unknown:
        raise Failed(f"not published in {edition}: {', '.join(unknown)} (have: {', '.join(pub)})")
    out = [pub[n] for n in names or pub]
    for g in out:
        if not g.get("sha256"):
            raise Failed(f"{g['name']}: no pinned sha256 to publish under")
    return out


def root_source(rec: dict, g: dict) -> str:
    by_name = {x["name"]: x for x in rec["gguf"]}
    while g["from"] in by_name:
        g = by_name[g["from"]]
    return g["from"]


def public_key(edition: str, g: dict, ext: str) -> str:
    return f"{edition}/{g['sha256']}.{ext}"


def cmd_download(rec: dict, args) -> None:
    """Each published GGUF from the public bucket, unless already in the cache and matching."""
    base = None  # read only when something is downloaded: a cache hit needs no URL
    for g in published(rec, args.names, args.edition):
        out = gguf_path(g["name"])
        if out.exists() and sha256(out) == g["sha256"]:
            print(f"  {out.name}: ok")
            continue
        base = base or config("LIKELY_R2_URL").rstrip("/")
        out.parent.mkdir(parents=True, exist_ok=True)
        tmp = out.with_name(out.name + ".tmp")
        print(f"  {out.name}: downloading")
        req = urllib.request.Request(f"{base}/{public_key(args.edition, g, 'gguf')}",
                                     headers={"User-Agent": USER_AGENT})
        try:
            with urllib.request.urlopen(req) as response, open(tmp, "wb") as f:
                shutil.copyfileobj(response, f, 1 << 20)
        except OSError as e:  # urllib's errors included
            tmp.unlink(missing_ok=True)
            raise Failed(f"{g['name']}: {e}") from None
        if not check_file(tmp, g["sha256"], quiet=True):
            tmp.unlink()
            raise Failed(f"{g['name']}: the download doesn't match the pinned hash")
        tmp.replace(out)
        print(f"  {out.name}: ok")


def cmd_upload(rec: dict, args) -> None:
    # Any other edition goes up whole, with its engine, or not at all.
    if args.edition != "dev":
        raise Failed(f"{args.edition}: an edition but dev is uploaded by `tools/edition.py cut`")
    put_r2(uploads(rec, args.edition))


class Upload(NamedTuple):
    """An object to put in R2. The metadata says what it is to someone who finds it by its hash
    alone (S3 metadata: ASCII only), and must carry its `sha256`."""
    bucket: str
    key: str
    path: Path
    content_type: str
    filename: str  # for Content-Disposition
    metadata: dict[str, str]


def record_name(edition: str) -> str:
    return f"editions/{edition}.toml in {REPO}"


def uploads(rec: dict, edition: str) -> list[Upload]:
    """Every published GGUF and its source's license, for the public bucket, and that source's
    files, for the private one. Every local file is hashed first."""
    record = record_name(edition)
    todo = []
    sources = {}
    for g in published(rec, [], edition):
        path = gguf_path(g["name"])
        if not path.exists() or sha256(path) != g["sha256"]:
            raise Failed(f"{g['name']}: not built or doesn't match: run `weights.py build` first")
        key = root_source(rec, g)
        src = rec["sources"][key]
        if src.get("license") not in LICENSES:
            raise Failed(f"sources.{key}: no license file for {src.get('license')!r}")
        made_from = f"https://huggingface.co/{src['repo']} at {src['commit']}"
        todo.append(Upload(PUBLIC_BUCKET, public_key(edition, g, "gguf"), path,
                           "application/octet-stream", f"{g['name']}.gguf", {
                               "sha256": g["sha256"], "name": g["name"], "edition": edition,
                               "made-from": made_from, "license": src["license"],
                               "record": record}))
        lic = LICENSES[src["license"]]
        todo.append(Upload(PUBLIC_BUCKET, public_key(edition, g, "LICENSE"), lic,
                           "text/plain; charset=utf-8", f"{g['name']}.LICENSE.txt", {
                               "sha256": sha256(lic), "name": f"{src['license']} license",
                               "license-of": public_key(edition, g, "gguf"), "record": record}))
        sources[key] = src
    for key, src in sources.items():
        for name, path, expected in source_files(key, src):
            if not path.exists() or sha256(path) != expected:
                raise Failed(f"{key}/{name}: missing or doesn't match: run `weights.py fetch`")
            todo.append(Upload(PRIVATE_BUCKET, expected, path, "application/octet-stream", name, {
                "sha256": expected, "name": name,
                "source": f"https://huggingface.co/{src['repo']}/blob/{src['commit']}/{name}",
                "license": src.get("license", "unknown"), "record": record}))
    return todo


def put_r2(todo: list[Upload]) -> None:
    """Puts each object in R2, unless its key is already there: then only its recorded hash is
    checked, since the locks wouldn't let it be overwritten anyway."""
    import boto3
    from boto3.s3.transfer import TransferConfig
    from botocore.config import Config
    from botocore.exceptions import ClientError

    s3 = boto3.client(
        "s3", endpoint_url=f"https://{config('CLOUDFLARE_ACCOUNT_ID')}.r2.cloudflarestorage.com",
        aws_access_key_id=config("R2_ACCESS_KEY_ID"),
        aws_secret_access_key=config("R2_SECRET_ACCESS_KEY"), region_name="auto",
        # botocore's default CRC checksums on every request: R2 doesn't need them.
        config=Config(request_checksum_calculation="when_required",
                      response_checksum_validation="when_required"))
    transfer = TransferConfig(multipart_threshold=64 << 20, multipart_chunksize=64 << 20)
    for bucket, key, path, content_type, filename, metadata in todo:
        where = f"{bucket}/{key}"
        try:
            head = s3.head_object(Bucket=bucket, Key=key)
        except ClientError as e:
            if e.response["Error"]["Code"] not in ("404", "NoSuchKey", "NotFound"):
                raise Failed(f"{where}: {e}") from None
            head = None
        if head is not None:
            there = head.get("Metadata", {})
            if there.get("sha256") != metadata["sha256"]:
                raise Failed(f"{where}: already there with another hash, and locked")
            # Locked, so metadata can't be changed in place: a difference is only reported.
            note = "" if there == metadata else ", with other metadata (locked: left as is)"
            print(f"  {where}: there ({path.name}{note})")
            continue
        print(f"  {where}: uploading {path.name} ({path.stat().st_size / 1e6:.1f} MB)")
        s3.upload_file(str(path), bucket, key, Config=transfer, ExtraArgs={
            "ContentType": content_type, "Metadata": metadata,
            # A browser saves the GGUF under its name, and shows the license.
            "ContentDisposition": ("inline" if content_type.startswith("text/") else "attachment")
                                  + f'; filename="{filename}"',
            # Never changes under its key.
            "CacheControl": "public, max-age=31536000, immutable"})
    print("all uploaded")


def gguf_info(path: str) -> tuple[dict, dict]:
    """(metadata values, tensors as {name: (type, shape, sha256)}), from gguf-py's own tools:
    gguf_dump for metadata and tensor types, gguf_hash for per-tensor hashes."""
    def tool(script: str, *args: str) -> str:
        r = subprocess.run([sys.executable, "-m", f"gguf.scripts.{script}", *args, path],
                           capture_output=True, text=True)
        if r.returncode != 0:
            last = (r.stderr.strip().splitlines() or [f"exit code {r.returncode}"])[-1]
            raise Failed(f"{script} {path}: {last}")
        return r.stdout

    dump = json.loads(tool("gguf_dump", "--json", "--json-array"))
    hashes = {}
    for line in tool("gguf_hash").splitlines():  # "sha256    <hex>  <file>:<tensor>"
        kind, digest, where = line.split(maxsplit=2)
        if kind == "sha256" and where != path:
            hashes[where.rsplit(":", 1)[1]] = digest
    if hashes.keys() != dump["tensors"].keys():
        # gguf_hash skips a few tensor names (attention biases, rotary inv_freq): hash those here.
        from gguf import GGUFReader

        for t in GGUFReader(path).tensors:
            if t.name not in hashes:
                hashes[t.name] = hashlib.sha256(t.data.tobytes()).hexdigest()
    tensors = {n: (t["type"], t["shape"], hashes[n]) for n, t in dump["tensors"].items()}
    return {k: v.get("value") for k, v in dump["metadata"].items()}, tensors


def cmd_compare(rec, args) -> None:
    (ma, ta), (mb, tb) = gguf_info(args.a), gguf_info(args.b)
    same = 0
    for name in sorted(ta.keys() | tb.keys()):
        x, y = ta.get(name), tb.get(name)
        if x == y:
            same += 1
        elif x is None or y is None:
            print(f"  {name}: only in {'B' if x is None else 'A'}")
        elif x[:2] != y[:2]:
            print(f"  {name}: {x[0]} {x[1]} vs {y[0]} {y[1]}")
        else:
            print(f"  {name}: data differs")
    print(f"{same}/{len(ta.keys() | tb.keys())} tensors identical")
    for key in sorted(ma.keys() | mb.keys()):
        if ma.get(key) != mb.get(key):
            print(f"  metadata {key}: {str(ma.get(key))[:60]} vs {str(mb.get(key))[:60]}")
    if same != len(ta.keys() | tb.keys()):
        raise Failed("tensors differ")


def hf_env() -> None:
    """huggingface_hub's settings, before it's imported."""
    os.environ.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")
    os.environ.setdefault("HF_XET_TELEMETRY_ENABLED", "0")
    # Hugging Face's CDN can throttle each connection (seen: ~35 KB/s), and Xet's adaptive
    # concurrency then backs off to one connection. A fixed number of parallel range requests
    # gets the full bandwidth.
    os.environ.setdefault("HF_XET_FIXED_DOWNLOAD_CONCURRENCY", "8")


def main() -> int:
    sys.stdout.reconfigure(line_buffering=True)  # keep our lines in order with subprocess output
    hf_env()
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    edition = argparse.ArgumentParser(add_help=False)
    edition.add_argument("--edition", default="dev")
    s = sub.add_parser("build", parents=[edition])
    s.add_argument("--force", action="store_true", help="rebuild even if up to date")
    s.add_argument("names", nargs="*", help="GGUFs to build, with their inputs (default: all)")
    sub.add_parser("fetch", parents=[edition])
    sub.add_parser("check", parents=[edition])
    s = sub.add_parser("compare")
    s.add_argument("a")
    s.add_argument("b")
    s = sub.add_parser("download", parents=[edition])
    s.add_argument("names", nargs="*", help="published GGUFs to download (default: all)")
    sub.add_parser("upload", parents=[edition])
    args = p.parse_args()
    # The rest need the venv's packages (huggingface_hub, gguf, boto3, the converter's).
    if args.cmd not in ("download", "check") and (code := rerun_in_venv(__file__)) is not None:
        return code
    rec = load(args.edition) if args.cmd != "compare" else None
    fn = {"build": cmd_build, "fetch": cmd_fetch, "check": cmd_check, "compare": cmd_compare,
          "download": cmd_download, "upload": cmd_upload}[args.cmd]
    try:
        fn(rec, args)
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
