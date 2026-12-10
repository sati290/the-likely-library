#!/usr/bin/env python3
"""Check that no edition record pinning an engine has changed since a base commit.

    python tools/check_editions.py BASE      e.g. origin/main

Once `tools/edition.py cut` has pinned a record's engine, the record never changes: a change is a
new edition (docs/decisions/0053-one-command-cuts-an-edition.md). For each editions/*.toml that has
an [engine] table at BASE, the working tree's file must be the same text (newlines aside), and
still there. Standard library only. Exits 1 and prints each problem if any.
"""

import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def git(*args: str) -> str:
    return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True,
                          encoding="utf-8", check=True).stdout


def problems(base: str) -> list[str]:
    out = []
    for name in git("ls-tree", "--name-only", base, "editions/").split():
        if not name.endswith(".toml"):
            continue
        was = git("show", f"{base}:{name}")
        if "engine" not in tomllib.loads(was):
            continue
        path = ROOT / name
        if not path.exists():
            out.append(f"{name}: pins an engine in {base}, and is gone")
        elif path.read_text(encoding="utf-8").replace("\r\n", "\n") != was.replace("\r\n", "\n"):
            out.append(f"{name}: pins an engine in {base}, and has changed: a change is a new edition")
    return out


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    found = problems(sys.argv[1])
    for p in found:
        print(p)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
