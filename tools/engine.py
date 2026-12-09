#!/usr/bin/env python3
"""Build the dev edition's engine for the browser: likely-wasm's `.wasm` and its wasm-bindgen glue.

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
"""

import argparse
import hashlib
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


def build() -> list[str]:
    cli = check_bindgen_cli()
    # A RUSTFLAGS in the environment would replace .cargo/config.toml's SIMD128 flag.
    env = {k: v for k, v in os.environ.items() if k != "RUSTFLAGS"}
    target = "wasm32-unknown-unknown"
    run(
        [tool("cargo"), "build", "--release", "--target", target,
         "-p", "likely-wasm"],
        ENGINE, env,
    )
    out = CACHE / "bindgen"
    shutil.rmtree(out, ignore_errors=True)
    run(
        [cli, "--target", "web", "--out-dir", str(out), "--out-name", "likely_wasm",
         str(ENGINE / "target" / target / "release" / "likely_wasm.wasm")],
        ROOT,
    )

    # One build, one name: the glue is generated with this `.wasm` and works with no other.
    wasm = out / "likely_wasm_bg.wasm"
    engine_hash = sha256(wasm)
    (CACHE / EDITION).mkdir(parents=True, exist_ok=True)
    keys = [f"{EDITION}/{engine_hash}.wasm", f"{EDITION}/{engine_hash}.js"]
    shutil.copyfile(wasm, CACHE / keys[0])
    shutil.copyfile(out / "likely_wasm.js", CACHE / keys[1])
    print(f"engine: {EDITION}/{engine_hash}")

    # Newlines as wasm-bindgen writes them, whatever the platform.
    DTS.write_bytes((out / "likely_wasm.d.ts").read_bytes())
    set_env(engine_hash)
    return keys


def set_env(engine_hash: str) -> None:
    """Sets the variable in app/.env.local, which Vite reads in every mode; other lines are kept."""
    lines = ENV_FILE.read_text(encoding="utf-8").splitlines() if ENV_FILE.exists() else []
    lines = [line for line in lines if not line.startswith(f"{ENV_VAR}=")]
    ENV_FILE.write_text("\n".join([*lines, f"{ENV_VAR}={engine_hash}"]) + "\n", encoding="utf-8")


def put_local(keys: list[str]) -> None:
    npx = tool("npx")
    for key in keys:
        path = CACHE / key
        run(
            [npx, "--no-install", "cf", "r2", "objects", "put", key, "--bucket-name", BUCKET,
             "--local", "--file", str(path), "--content-type", CONTENT_TYPES[path.suffix]],
            APP,
        )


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
            put_local(build())
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
