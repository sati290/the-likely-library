#!/usr/bin/env python3
"""Build the dev edition's engine for the app: likely-wasm's `.wasm` and its wasm-bindgen glue.

    python tools/engine.py build       build, name by hash, put into the app's local R2

An edition's engine is the `.wasm` and the glue made with it, served from R2 as
`<edition>/<sha256>.wasm` and `<edition>/<sha256>.js`; the app imports the glue at runtime
(docs/decisions/0047-engine-wasm-and-glue-per-edition.md). `build`:

1. checks the wasm-bindgen CLI is the version in engine/Cargo.lock (they must match exactly);
2. builds likely-wasm with its `bindgen` feature, from engine/ so .cargo/config.toml turns SIMD128
   on (docs/decisions/0044-wasm-simd128-only.md), and runs `wasm-bindgen --target web`;
3. names both files by their SHA-256 in .cache/engine/dev/ and writes their keys to
   .cache/engine/dev.json, which the app's build reads;
4. copies the generated .d.ts to app/src/engine/likely_wasm.d.ts (committed: the app's types, and
   CI checks it matches a fresh build);
5. puts both files into the app's local R2 (`cf r2 objects put --local`, from app/, so into
   app/.cloudflare/state/), where `npm run dev`, `npm run preview` and the Playwright tests serve
   them.

The dev edition's hashes aren't pinned anywhere: they change with every engine change. A frozen
edition's engine is a golden build uploaded once, and its record pins that.
Needs the pinned Rust toolchain (rustup), the wasm-bindgen CLI and app/'s `npm ci`.
Standard library only.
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
DTS = APP / "src" / "engine" / "likely_wasm.d.ts"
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
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build() -> dict[str, str]:
    cli = check_bindgen_cli()
    # A RUSTFLAGS in the environment would replace .cargo/config.toml's SIMD128 flag.
    env = {k: v for k, v in os.environ.items() if k != "RUSTFLAGS"}
    target = "wasm32-unknown-unknown"
    run(
        [tool("cargo"), "build", "--release", "--target", target,
         "-p", "likely-wasm", "--features", "bindgen"],
        ENGINE, env,
    )
    out = CACHE / "bindgen"
    shutil.rmtree(out, ignore_errors=True)
    run(
        [cli, "--target", "web", "--out-dir", str(out), "--out-name", "likely_wasm",
         str(ENGINE / "target" / target / "release" / "likely_wasm.wasm")],
        ROOT,
    )

    edition = CACHE / EDITION
    edition.mkdir(parents=True, exist_ok=True)
    keys = {}
    for name, source in [("wasm", out / "likely_wasm_bg.wasm"), ("glue", out / "likely_wasm.js")]:
        key = f"{EDITION}/{sha256(source)}{source.suffix}"
        shutil.copyfile(source, CACHE / key)
        keys[name] = key
        print(f"{name}: {key}")
    (CACHE / f"{EDITION}.json").write_text(json.dumps(keys, indent=2) + "\n", encoding="utf-8")

    DTS.parent.mkdir(parents=True, exist_ok=True)
    # Newlines as wasm-bindgen writes them, whatever the platform.
    DTS.write_bytes((out / "likely_wasm.d.ts").read_bytes())
    return keys


def put_local(keys: dict[str, str]) -> None:
    npx = tool("npx")
    for key in keys.values():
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
    parser.parse_args()
    try:
        put_local(build())
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
