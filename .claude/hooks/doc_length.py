"""PostToolUse hook (Edit, Write): when the Markdown file just edited is over its line budget,
passes tools/check_docs.py's advisory warning to Claude, without blocking anything.
"""

import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools"))

from check_docs import length_warning  # noqa: E402


def main():
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    path = (event.get("tool_input") or {}).get("file_path") or ""
    if not path.endswith(".md"):
        return 0
    rel = os.path.relpath(os.path.abspath(path), ROOT).replace(os.sep, "/")
    if rel.startswith("../") or not os.path.isfile(os.path.join(ROOT, rel)):
        return 0
    warning = length_warning(rel)
    if warning:
        print(json.dumps({"hookSpecificOutput": {
            "hookEventName": "PostToolUse", "additionalContext": warning}}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
