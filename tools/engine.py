#!/usr/bin/env python3
"""Build an edition's engine for the browser: likely-wasm's `.wasm` and its wasm-bindgen glue.

    python tools/engine.py build             build, name by hash, put into the app's local R2
    python tools/engine.py bindgen-version   the wasm-bindgen version in engine/Cargo.lock

What it writes and why: tools/README.md#enginepy-the-engines-browser-build. `build`:

1. checks the wasm-bindgen CLI is the version in engine/Cargo.lock (they must match exactly);
2. builds likely-wasm from engine/, so .cargo/config.toml turns SIMD128 on
   (docs/decisions/0044-wasm-simd128-only.md), and runs `wasm-bindgen --target web`;
3. names the `.wasm` and its glue by the `.wasm`'s SHA-256 in .cache/engine/dev/, and sets
   VITE_DEV_ENGINE_HASH to it in app/.env.local, keeping the file's other lines;
4. copies the generated .d.ts to app/src/engine/likely_wasm.d.ts;
5. puts both files into the app's local R2 (`cf r2 objects put --local`, from app/).

A frozen or candidate edition's golden build is made by tools/edition.py, with `build` and
`put_local` from here.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ENGINE = ROOT / "engine"
APP = ROOT / "app"
CACHE = ROOT / ".cache" / "engine"
BINDGEN = CACHE / "bindgen"
DTS = APP / "src" / "engine" / "likely_wasm.d.ts"
ENV_FILE = APP / ".env.local"
ENV_VAR = "VITE_DEV_ENGINE_HASH"
BUCKET = "likely-editions"
EDITION = "dev"

CONTENT_TYPES = {".wasm": "application/wasm", ".js": "text/javascript; charset=utf-8"}


class Failed(Exception):
    pass


def run(command: list[str], cwd: Path, env: dict[str, str] | None = None) -> str:
    print("$", " ".join(command), flush=True)
    result = subprocess.run(command, cwd=cwd, env=env, stdout=subprocess.PIPE, text=True)
    if result.returncode != 0:
        raise Failed(f"{command[0]} failed (exit {result.returncode})")
    return result.stdout


def tool(name: str) -> str:
    path = shutil.which(name)
    if path is None:
        raise Failed(f"{name} not found on PATH")
    return path


def locked_bindgen_version() -> str:
    lock = (ENGINE / "Cargo.lock").read_text(encoding="utf-8")
    match = re.search(r'\[\[package\]\]\r?\nname = "wasm-bindgen"\r?\nversion = "([^"]+)"', lock)
    if match is None:
        raise Failed("wasm-bindgen isn't in engine/Cargo.lock")
    return match.group(1)


def check_bindgen_cli() -> str:
    want = locked_bindgen_version()
    cli = tool("wasm-bindgen")
    have = run([cli, "--version"], ROOT).split()[-1]
    if have != want:
        raise Failed(
            f"wasm-bindgen CLI {have}, but engine/Cargo.lock has {want}: "
            f"cargo install wasm-bindgen-cli --locked --version {want}"
        )
    return cli


def sha256(path: Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def build(edition: str) -> str:
    """Builds the engine into .cache/engine/<edition>/, named by the `.wasm`'s SHA-256, and
    returns that hash. The generated types are left in .cache/engine/bindgen/."""
    cli = check_bindgen_cli()
    # A RUSTFLAGS in the environment would replace .cargo/config.toml's SIMD128 flag.
    env = {k: v for k, v in os.environ.items() if k != "RUSTFLAGS"}
    target = "wasm32-unknown-unknown"
    # Panic locations embed source paths: the dependencies' under CARGO_HOME, the standard
    # library's under the toolchain (both in the home directory, with the user's name) and the
    # repo's own. Remapped, since a cut edition's build is public; the standard library to the
    # /rustc/<commit> it has without a remap. A --config array is joined to
    # .cargo/config.toml's, so the SIMD128 flag stays.
    rustc = tool("rustc")
    sysroot = run([rustc, "--print", "sysroot"], ENGINE).strip()
    rustc_commit = re.search(r"^commit-hash: (\S+)$", run([rustc, "-vV"], ENGINE), re.M).group(1)
    cargo_home = Path(env.get("CARGO_HOME") or Path.home() / ".cargo").resolve()
    remap = [f"--remap-path-prefix={Path(sysroot) / 'lib' / 'rustlib' / 'src' / 'rust'}=/rustc/{rustc_commit}",
             f"--remap-path-prefix={cargo_home}=/cargo", f"--remap-path-prefix={ROOT}=/likely"]
    run(
        [tool("cargo"), "build", "--release", "--target", target, "-p", "likely-wasm",
         "--config", f"target.{target}.rustflags={json.dumps(remap)}"],
        ENGINE, env,
    )
    shutil.rmtree(BINDGEN, ignore_errors=True)
    run(
        [cli, "--target", "web", "--out-dir", str(BINDGEN), "--out-name", "likely_wasm",
         str(ENGINE / "target" / target / "release" / "likely_wasm.wasm")],
        ROOT,
    )

    # One build, one name: the glue is generated with this `.wasm` and works with no other.
    wasm = BINDGEN / "likely_wasm_bg.wasm"
    engine_hash = sha256(wasm)
    (_, wasm_path), (_, js_path) = objects(edition, engine_hash)
    wasm_path.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(wasm, wasm_path)
    shutil.copyfile(BINDGEN / "likely_wasm.js", js_path)
    print(f"engine: {edition}/{engine_hash}")
    return engine_hash


def objects(edition: str, engine_hash: str) -> list[tuple[str, Path]]:
    """A build's `.wasm` and glue, as (R2 key, file in .cache/engine/): `<edition>/<sha256>.wasm`,
    `.js` in both."""
    keys = [f"{edition}/{engine_hash}{ext}" for ext in (".wasm", ".js")]
    return [(key, CACHE / key) for key in keys]


def set_env(file: Path, var: str, value: str) -> None:
    """Sets `var` in a `.env` file, which Vite reads; the file's other lines are kept."""
    lines = file.read_text(encoding="utf-8").splitlines() if file.exists() else []
    lines = [line for line in lines if not line.startswith(f"{var}=")]
    file.write_text("\n".join([*lines, f"{var}={value}"]) + "\n", encoding="utf-8")


def put_local(todo: list[tuple[str, Path, str]]) -> None:
    """Puts (key, file, content type) into the app's local R2 bucket."""
    npx = tool("npx")
    for key, path, content_type in todo:
        run(
            [npx, "--no-install", "cf", "r2", "objects", "put", key, "--bucket-name", BUCKET,
             "--local", "--file", str(path), "--content-type", content_type],
            APP,
        )


def build_dev() -> None:
    engine_hash = build(EDITION)
    # Newlines as wasm-bindgen writes them, whatever the platform.
    DTS.write_bytes((BINDGEN / "likely_wasm.d.ts").read_bytes())
    set_env(ENV_FILE, ENV_VAR, engine_hash)
    put_local([(key, path, CONTENT_TYPES[path.suffix]) for key, path in objects(EDITION, engine_hash)])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build", help="build, name by hash, put into the app's local R2")
    commands.add_parser("bindgen-version", help="the wasm-bindgen version in engine/Cargo.lock")
    args = parser.parse_args()
    try:
        if args.command == "bindgen-version":
            print(locked_bindgen_version())
        else:
            build_dev()
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
