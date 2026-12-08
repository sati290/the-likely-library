"""Stop hook: runs tools/check_docs.py when docs/ differs from origin/main (committed or not).

Exit 2 sends the problems back to Claude, which keeps working until they're fixed. Once a stop
has been blocked, the next one isn't (`stop_hook_active`), so a fix Claude can't make doesn't
loop: problems left then are shown to the user instead. CI still runs the check on the pull request.
"""

import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def git(*args):
    r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else ""


def docs_changed():
    base = git("merge-base", "HEAD", "origin/main")
    committed = git("diff", "--name-only", base, "HEAD", "--", "docs") if base else ""
    uncommitted = git("status", "--porcelain", "--", "docs")
    return bool(committed or uncommitted)


def main():
    try:
        event = json.load(sys.stdin)
    except ValueError:
        event = {}
    if not docs_changed():
        return 0
    r = subprocess.run(
        [sys.executable, os.path.join(ROOT, "tools", "check_docs.py")],
        cwd=ROOT, capture_output=True, text=True,
    )
    if r.returncode == 0:
        return 0
    if event.get("stop_hook_active"):
        print(json.dumps({"systemMessage": "tools/check_docs.py still finds problems:\n" + r.stdout}))
        return 0
    print("docs/ changed and tools/check_docs.py found problems; fix them:\n" + r.stdout, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
