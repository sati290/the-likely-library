"""Checks the docs' links and indexes (the rules in CLAUDE.md). Standard library only.

    python tools/check_docs.py

Checks that:
- every relative link in a Markdown file, and its #anchor, resolves;
- every `path/to/file.md#anchor` cited in another tracked file (code comments, config) resolves;
- no lasting doc links the roadmap or a brief, except from a `Status: planned` marker;
- every file under docs/ is listed in its folder's README.md (CLAUDE.md for docs/ itself,
  docs/roadmap.md for the briefs in docs/roadmap/);
and warns, without failing, when a Markdown file is over its line budget (LENGTH_BUDGETS).

Prints one line per problem or warning and exits 1 if there are any problems.
"""

import os
import posixpath
import re
import subprocess
import sys
from urllib.parse import unquote

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# A fenced code block, also indented (in a list) or opened with more than three backticks.
FENCE = re.compile(r"^[ \t]*(`{3,}|~{3,})[^\n]*\n.*?^[ \t]*\1[ \t]*$", re.S | re.M)
INLINE_CODE = re.compile(r"`[^`\n]*`")
# [text](target) or ![alt](target "title"), and reference definitions `[label]: target`
# (not footnotes, `[^1]: text`).
INLINE_LINK = re.compile(r"\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
REF_LINK = re.compile(r"^\s*\[(?!\^)[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)", re.M)
# A repo path to a Markdown file cited outside Markdown, e.g. docs/architecture.md#determinism.
CITED = re.compile(r"(?<![\w./-])((?:[\w.-]+/)+[\w.-]+\.md)(#[\w-]+)?")
# ATX (`## Title`) and setext (`Title` over a line of = or -) headings.
HEADING = re.compile(
    r"^(?:#{1,6}[ \t]+(?P<atx>.*?)[ \t]*#*[ \t]*|(?P<setext>[^\n]*\S[^\n]*)\n[ \t]{0,3}(?:=+|-+)[ \t]*)$",
    re.M,
)

# Tracked files and their folders, spelled as in git. Existence is checked against these, not the
# filesystem, so a link with the wrong case fails on Windows and macOS just as it does on GitHub.
FILES, DIRS = set(), {""}


def tracked_files():
    out = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout
    files = sorted(f for f in out.split("\0") if f and os.path.isfile(os.path.join(ROOT, f)))
    FILES.update(files)
    for f in files:
        while "/" in f:
            f = f.rsplit("/", 1)[0]
            DIRS.add(f)
    return files


def resolve(folder, path):
    """`path` relative to `folder`, or to the repo root if it starts with /. None if it leaves the repo."""
    joined = path.lstrip("/") if path.startswith("/") else posixpath.join(folder, path)
    resolved = posixpath.normpath(joined) if joined else "."
    if resolved == ".." or resolved.startswith("../"):
        return None
    return "" if resolved == "." else resolved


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
        for m in HEADING.finditer(body):
            s = slug(m.group("atx") if m.group("atx") is not None else m.group("setext"))
            n = seen.get(s, 0)
            seen[s] = n + 1
            found.add(s if n == 0 else f"{s}-{n}")
        found.update(re.findall(r"<a\s+(?:id|name)=\"([^\"]+)\"", body))
        _anchors[path] = found
    return _anchors[path]


def check_target(source, target, problems):
    path, _, anchor = unquote(target).partition("#")
    resolved = resolve(posixpath.dirname(source), path) if path else source
    if resolved is None:
        problems.append(f"{source}: link leaves the repo {target}")
    elif resolved not in FILES and resolved not in DIRS:
        problems.append(f"{source}: broken link {target}")
    elif anchor and resolved in FILES and resolved.endswith(".md") and anchor not in anchors(resolved):
        problems.append(f"{source}: no heading for #{anchor} in {target}")


def links(text):
    text = INLINE_CODE.sub("", FENCE.sub("", text))
    return INLINE_LINK.findall(text) + REF_LINK.findall(text)


def is_external(target):
    return re.match(r"^[a-z][a-z0-9+.-]*:", target, re.I) is not None or target.startswith("//")


# The roadmap and its briefs are temporary: a lasting doc links them only from a `Status: planned`
# marker. CLAUDE.md (the index), the roadmap's own files and other temporary docs may.
ROADMAP = re.compile(r"^docs/roadmap(\.md$|/)")
MAY_LINK_ROADMAP = re.compile(r"^(CLAUDE\.md|docs/roadmap\.md|docs/roadmap/|docs/ui/)")
PLANNED = re.compile(r"Status: planned\W{0,4}$")


def check_roadmap_links(path, problems):
    if MAY_LINK_ROADMAP.match(path):
        return
    text = INLINE_CODE.sub("", FENCE.sub("", read(path)))

    def into_roadmap(target):
        if is_external(target):
            return False
        resolved = resolve(posixpath.dirname(path), unquote(target).partition("#")[0])
        return bool(resolved) and ROADMAP.match(resolved)

    for m in INLINE_LINK.finditer(text):
        if not into_roadmap(m.group(1)):
            continue
        start = text.rfind("[", 0, m.start())  # the link text's opening bracket
        before = text[max(start - 60, 0) : start if start >= 0 else m.start()]
        if not PLANNED.search(before.rstrip().replace("\n", " ")):
            problems.append(f"{path}: links the roadmap ({m.group(1)}) outside a `Status: planned` marker")
    # A reference definition has no marker before it, so none may point into the roadmap.
    for target in REF_LINK.findall(text):
        if into_roadmap(target):
            problems.append(f"{path}: links the roadmap ({target}) from a reference definition")


def check_markdown(path, problems):
    for target in links(read(path)):
        if not is_external(target):
            check_target(path, target, problems)
    check_roadmap_links(path, problems)


def check_citations(path, top_dirs, problems):
    try:
        text = read(path)
    except UnicodeDecodeError:
        return  # binary
    for m in CITED.finditer(text):
        cited = m.group(1)
        if cited.split("/")[0] in top_dirs:
            if cited not in FILES:
                problems.append(f"{path}: cites missing {cited}")
            elif m.group(2) and m.group(2)[1:] not in anchors(cited):
                problems.append(f"{path}: no heading for {m.group(2)} in {cited}")


def listed_paths(index):
    """Paths an index names, resolved from its folder: link targets and `code` spans."""
    text = read(index)
    folder = posixpath.dirname(index)
    named = [unquote(t).partition("#")[0] for t in links(text) if not is_external(t)]
    named += re.findall(r"`([^`\n]+)`", text)
    return {resolve(folder, n) for n in named if n}


def check_indexes(files, problems):
    for path in files:
        if not path.startswith("docs/"):
            continue
        folder, name = posixpath.split(path)
        if name == "README.md" and folder != "docs":
            continue
        # docs/ is indexed by CLAUDE.md, and the briefs in docs/roadmap/ by docs/roadmap.md.
        index = {"docs": "CLAUDE.md", "docs/roadmap": "docs/roadmap.md"}.get(folder, f"{folder}/README.md")
        if index not in FILES:
            problems.append(f"{path}: its folder has no README.md index")
        elif path not in listed_paths(index):
            problems.append(f"{path}: not listed in {index}")


# Line budgets, first match wins: architecture.md states rules, a README next to code gives
# commands, and the rest stays under CLAUDE.md's ~200 lines. Research studies have none.
LENGTH_BUDGETS = [
    (re.compile(r"^docs/research/"), None),
    (re.compile(r"^docs/architecture\.md$"), 120),
    (re.compile(r"^(engine|tools|app)/README\.md$"), 150),
    (re.compile(r""), 200),
]


def length_warning(path):
    """The warning for a Markdown file over its line budget, else None. Also used by
    .claude/hooks/doc_length.py after each edit."""
    budget = next(b for pattern, b in LENGTH_BUDGETS if pattern.match(path))
    lines = read(path).count("\n")
    if budget is None or lines <= budget:
        return None
    return (f"{path}: {lines} lines, over its budget of {budget}. Consider whether the lines "
            "added are truly needed, and cut detail rather than split; if they stay, tell the user.")


def main():
    files = tracked_files()
    top_dirs = {f.split("/")[0] for f in files if "/" in f}
    problems, warnings = [], []
    for path in files:
        if path.endswith(".md"):
            check_markdown(path, problems)
            if warning := length_warning(path):
                warnings.append(warning)
        else:
            check_citations(path, top_dirs, problems)
    check_indexes(files, problems)
    for p in problems:
        print(p)
    for w in warnings:
        # In GitHub Actions, an annotation on the pull request.
        print(f"::warning::{w}" if os.environ.get("GITHUB_ACTIONS") else f"warning: {w}")
    print(f"{len(problems)} problem(s), {len(warnings)} warning(s) in {len(files)} files")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
