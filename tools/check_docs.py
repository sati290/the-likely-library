"""Checks the docs' links and indexes (the rules in CLAUDE.md). Standard library only.

    python tools/check_docs.py

Checks that:
- every relative link in a Markdown file, and its #anchor, resolves;
- every `path/to/file.md#anchor` cited in another tracked file (code comments, config) resolves;
- every file under docs/ is listed in its folder's README.md (CLAUDE.md for docs/ itself).

Prints one line per problem and exits 1 if there are any.
"""

import os
import re
import subprocess
import sys
from urllib.parse import unquote

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

FENCE = re.compile(r"^(```|~~~).*?^\1", re.S | re.M)
INLINE_CODE = re.compile(r"`[^`\n]*`")
# [text](target) or ![alt](target "title"), and reference definitions `[label]: target`.
INLINE_LINK = re.compile(r"\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
REF_LINK = re.compile(r"^\s*\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)", re.M)
# A repo path to a Markdown file cited outside Markdown, e.g. docs/spec/engine.md#kv-cache.
CITED = re.compile(r"(?<![\w./-])((?:[\w.-]+/)+[\w.-]+\.md)(#[\w-]+)?")


def tracked_files():
    out = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout
    return sorted(f for f in out.split("\0") if f and os.path.isfile(os.path.join(ROOT, f)))


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


def slug(heading):
    """GitHub's heading anchor: rendered text, lowercased, punctuation dropped, spaces to hyphens."""
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading)  # links keep their text
    text = re.sub(r"<[^>]+>", "", text)  # inline HTML
    text = text.replace("`", "").replace("*", "").strip().lower()
    text = re.sub(r"[^\w\- ]", "", text)
    return text.replace(" ", "-")


_anchors = {}


def anchors(path):
    if path not in _anchors:
        found, seen = set(), {}
        body = FENCE.sub("", read(path))
        for m in re.finditer(r"^#{1,6}\s+(.*?)\s*#*\s*$", body, re.M):
            s = slug(m.group(1))
            n = seen.get(s, 0)
            seen[s] = n + 1
            found.add(s if n == 0 else f"{s}-{n}")
        found.update(re.findall(r"<a\s+(?:id|name)=\"([^\"]+)\"", body))
        _anchors[path] = found
    return _anchors[path]


def check_target(source, target, problems):
    """`target` is relative to `source`'s folder, or to the repo root if it starts with /."""
    path, _, anchor = unquote(target).partition("#")
    if path.startswith("/"):
        resolved = path.lstrip("/")
    elif path:
        resolved = os.path.normpath(os.path.join(os.path.dirname(source), path)).replace(os.sep, "/")
    else:
        resolved = source
    full = os.path.join(ROOT, resolved)
    if not os.path.exists(full):
        problems.append(f"{source}: broken link {target}")
    elif anchor and resolved.endswith(".md") and os.path.isfile(full) and anchor not in anchors(resolved):
        problems.append(f"{source}: no heading for #{anchor} in {target}")


def links(text):
    text = INLINE_CODE.sub("", FENCE.sub("", text))
    return INLINE_LINK.findall(text) + REF_LINK.findall(text)


def is_external(target):
    return re.match(r"^[a-z][a-z0-9+.-]*:", target, re.I) is not None or target.startswith("//")


def check_markdown(path, problems):
    for target in links(read(path)):
        if not is_external(target):
            check_target(path, target, problems)


def check_citations(path, top_dirs, problems):
    try:
        text = read(path)
    except UnicodeDecodeError:
        return  # binary
    for m in CITED.finditer(text):
        cited = m.group(1)
        if cited.split("/")[0] in top_dirs:
            full = os.path.join(ROOT, cited)
            if not os.path.isfile(full):
                problems.append(f"{path}: cites missing {cited}")
            elif m.group(2) and m.group(2)[1:] not in anchors(cited):
                problems.append(f"{path}: no heading for {m.group(2)} in {cited}")


def listed_names(index):
    """File names an index mentions: link targets and `code` spans."""
    text = read(index)
    names = {os.path.basename(unquote(t).partition("#")[0]) for t in links(text)}
    names.update(os.path.basename(c) for c in re.findall(r"`([^`\n]+)`", text))
    return names


def check_indexes(files, problems):
    for path in files:
        if not path.startswith("docs/"):
            continue
        folder, name = os.path.split(path)
        if name == "README.md" and folder != "docs":
            continue
        index = "CLAUDE.md" if folder == "docs" else f"{folder}/README.md"
        if not os.path.isfile(os.path.join(ROOT, index)):
            problems.append(f"{path}: its folder has no README.md index")
        elif name not in listed_names(index):
            problems.append(f"{path}: not listed in {index}")


def main():
    files = tracked_files()
    top_dirs = {f.split("/")[0] for f in files if "/" in f}
    problems = []
    for path in files:
        if path.endswith(".md"):
            check_markdown(path, problems)
        else:
            check_citations(path, top_dirs, problems)
    check_indexes(files, problems)
    for p in problems:
        print(p)
    print(f"{len(problems)} problem(s) in {len(files)} files")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
