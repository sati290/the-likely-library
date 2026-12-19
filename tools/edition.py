#!/usr/bin/env python3
"""Cut an edition: everything its record pins, built, checked and put into R2, in one command.

    python tools/edition.py cut EDITION [--local-only] [--update-env] [--force]
    python tools/edition.py local dev

`local dev` downloads the dev edition's published GGUF from public R2 (as weights.py download)
and puts it into the app's local R2, for `npm run dev:engine`; its engine is tools/engine.py build's.

EDITION's record, editions/<EDITION>.toml, is written by hand first, with no [selftest] or
[engine] table: the sources, llama.cpp, commands and GGUFs, exactly one of them published. `cut`
then:

1. builds and checks the published GGUF, with its inputs (tools/weights.py build);
2. makes the golden engine build (tools/engine.py's build, into .cache/engine/<EDITION>/) from a
   clean git tree, runs the self-test's find and decode on it in Node (tools/selftest.mjs), and
   appends their golden values to the record as [selftest]
   (docs/decisions/0066-self-test-golden-values-in-the-record.md), then the build's hash and
   commit as [engine] (docs/decisions/0047-engine-wasm-and-glue-per-edition.md);
3. puts the GGUF and the engine into the app's local R2, for `npm run preview`;
4. fetches the GGUF's source and uploads the GGUF, its license and the source's files, and the
   engine's `.wasm` and glue, to R2 (skipped with --local-only);
5. with --update-env, names EDITION in app/.env.deploy, the edition `npm run deploy` serves
   (not with --local-only: a deploy would serve an edition that isn't in R2).

A record that already pins an engine (a cut that stopped partway) reuses that build from
.cache/engine/<EDITION>/ and never rebuilds it: a pinned hash never changes
(docs/decisions/0048-deployed-site-on-v1-rc-editions.md). Every step is skipped or checked when
already done, so running it again is safe. The engine is built from a clean commit on
origin/main; --force builds it anyway, recording the commit as `<sha>-dirty` or `<sha>-<branch>`,
and such a build only goes into the local R2 (--local-only), never into R2, whose keys are locked. Why one command: docs/decisions/0053-one-command-cuts-an-edition.md.

`cut` runs in tools/.venv, like weights.py (it reruns itself there), and needs Node; R2's keys as
for weights.py upload. `local` needs only the standard library and LIKELY_R2_URL.
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
from argparse import Namespace
from pathlib import Path

import engine
import weights
from weights import Failed, Upload

ROOT = weights.ROOT
DEPLOY_ENV = ROOT / "app" / ".env.deploy"
DEPLOY_VAR = "VITE_EDITION"
# As app/edition.ts accepts: an R2 key prefix, the same whatever the file system's case rules.
NAME = re.compile(r"[a-z0-9.-]+")
# The self-test's sample, the app's, and the script that gets its golden values.
SAMPLE = ROOT / "app" / "src" / "selftest.json"
SELFTEST = ROOT / "tools" / "selftest.mjs"


def git(*args: str) -> str:
    result = subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True)
    if result.returncode != 0:
        raise Failed(f"git {args[0]} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def commit(force: bool) -> str:
    """HEAD, if it's on origin/main and the tree is clean (untracked files included): a commit that
    outlives the branch it was cut from, since branches are squash-merged. Otherwise refused, or,
    forced, marked `-dirty`, or with the branch's name (`-unmerged` when detached), a build only
    the local R2 takes."""
    head = git("rev-parse", "HEAD")
    if git("status", "--porcelain"):
        problem, mark = "the git tree has changes", "dirty"
    elif subprocess.run(["git", "-C", str(ROOT), "merge-base", "--is-ancestor", "HEAD",
                         "origin/main"]).returncode != 0:
        branch = git("rev-parse", "--abbrev-ref", "HEAD")
        problem, mark = "HEAD isn't on origin/main", "unmerged" if branch == "HEAD" else branch
    else:
        return head
    if not force:
        raise Failed(f"{problem}: cut from a clean, fresh main, or pass --force")
    return f"{head}-{mark}"


def check_record(edition: str, rec: dict) -> dict:
    """The record's one published GGUF: the app loads exactly one."""
    if edition == "dev":
        raise Failed("dev is never cut: it stays local (tools/engine.py build)")
    if "selftest" in rec and "engine" not in rec:
        raise Failed(f"{edition}: [selftest] is cut's to write, with [engine]: take it out")
    published = weights.published(rec, [], edition)
    if len(published) != 1:
        raise Failed(f"{edition} publishes {len(published)} GGUFs; the app loads exactly one")
    return published[0]


def gguf_local(edition: str, gguf: dict) -> tuple[str, Path, str]:
    """A GGUF's entry for engine.put_local: its key, its file in .cache/weights/, its content type."""
    return weights.public_key(edition, gguf, "gguf"), weights.gguf_path(gguf["name"]), "application/octet-stream"


def golden(edition: str, engine_hash: str, gguf: dict) -> dict:
    """The self-test's golden values on the build: its find's address and decode's fingerprint."""
    node = shutil.which("node")
    if node is None:
        raise Failed("node not found on PATH: the self-test's golden values need it")
    (_, wasm), (_, js) = engine.objects(edition, engine_hash)
    result = subprocess.run([node, str(SELFTEST), str(js), str(wasm), str(weights.gguf_path(gguf["name"])),
                             str(SAMPLE)], stdout=subprocess.PIPE, text=True)
    if result.returncode != 0:
        raise Failed(f"the self-test's golden values: node {SELFTEST.name} failed (exit {result.returncode})")
    return json.loads(result.stdout)


def build_and_pin(edition: str, built_from: str, gguf: dict) -> str:
    """Makes the golden engine build, gets the self-test's golden values on it and appends both to
    the record, as [selftest] and [engine], as text, so the record's comments and layout stay as
    written. The build's hash."""
    print("engine:")
    engine_hash = engine.build(edition)
    print("self-test:")
    values = golden(edition, engine_hash, gguf)
    print(f"  address {values['address']}, fingerprint {values['fingerprint']}")
    path = weights.record_path(edition)
    text = path.read_text(encoding="utf-8").rstrip("\n")
    path.write_text(
        f"{text}\n\n"
        "# The self-test's golden values (tools/edition.py cut, on the build below): the address find\n"
        "# gives the app's sample (app/src/selftest.json), and the fingerprint of decoding it.\n"
        "[selftest]\n"
        f'address = "{values["address"]}"\n'
        f'fingerprint = "{values["fingerprint"]}"\n\n'
        "# The golden engine build (tools/edition.py cut): likely-wasm's .wasm and its glue, named by\n"
        "# the .wasm's SHA-256, and the commit it was built from.\n"
        "[engine]\n"
        f'sha256 = "{engine_hash}"\n'
        f'commit = "{built_from}"\n',
        encoding="utf-8",
    )
    print(f"  pinned in {path.relative_to(ROOT).as_posix()}")
    return engine_hash


def check_pinned(edition: str, engine_hash: str) -> None:
    """The pinned build is in .cache/engine/, as built: it's never rebuilt."""
    (_, wasm), (_, js) = engine.objects(edition, engine_hash)
    for path in (wasm, js):
        if not path.exists():
            raise Failed(f"{edition} pins engine {engine_hash}, but {path} isn't here: "
                         "a golden build is never rebuilt")
    if not weights.check_file(wasm, engine_hash):
        raise Failed(f"{wasm}: doesn't match the pinned hash")


def engine_uploads(edition: str, engine_hash: str, built_from: str) -> list[Upload]:
    (wasm_key, wasm), (js_key, js) = engine.objects(edition, engine_hash)
    common = {"edition": edition, "commit": built_from, "record": weights.record_name(edition)}
    return [
        Upload(weights.PUBLIC_BUCKET, wasm_key, wasm, engine.CONTENT_TYPES[".wasm"],
               "likely_wasm.wasm", {"sha256": engine_hash, "name": "likely-wasm", **common}),
        Upload(weights.PUBLIC_BUCKET, js_key, js, engine.CONTENT_TYPES[".js"],
               "likely_wasm.js", {"sha256": weights.sha256(js), "name": "likely-wasm glue",
                                  "glue-of": wasm_key, **common}),
    ]


def cut(args: Namespace) -> None:
    edition = args.edition
    if not NAME.fullmatch(edition):
        raise Failed(f"not an edition name: {edition!r} (lowercase letters, digits, '.' and '-')")
    if args.local_only and args.update_env:
        raise Failed("--update-env with --local-only: a deploy would serve an edition not in R2")
    if not weights.record_path(edition).exists():
        raise Failed(f"no record: {weights.record_path(edition).relative_to(ROOT).as_posix()}")
    rec = weights.load(edition)
    gguf = check_record(edition, rec)
    pinned = rec.get("engine")
    if pinned is not None and not (pinned.get("sha256") and pinned.get("commit")):
        raise Failed(f"{edition}: [engine] needs both sha256 and commit")
    # Before the long steps, and only when the engine is still to be built.
    built_from = pinned["commit"] if pinned else commit(args.force)
    if "-" in built_from and not args.local_only:  # a bare commit is hex
        raise Failed(f"the engine is built from {built_from}: such a build goes only into the "
                     "local R2 (--local-only), never into R2")

    print("weights:")
    weights.build(rec, [gguf["name"]])
    if pinned:
        engine_hash = pinned["sha256"]
        check_pinned(edition, engine_hash)
    else:
        engine_hash = build_and_pin(edition, built_from, gguf)

    print("local R2:")
    engine.put_local([(key, path, engine.CONTENT_TYPES[path.suffix])
                      for key, path in engine.objects(edition, engine_hash)]
                     + [gguf_local(edition, gguf)])

    if not args.local_only:
        print("R2:")
        weights.fetch(rec)  # the source's files, archived with the GGUF
        weights.put_r2(weights.uploads(rec, edition) + engine_uploads(edition, engine_hash, built_from))
    if args.update_env:
        engine.set_env(DEPLOY_ENV, DEPLOY_VAR, edition)
        print(f"env: {DEPLOY_VAR}={edition} in {DEPLOY_ENV.relative_to(ROOT).as_posix()}")
    print(f"{edition}: cut, engine {engine_hash}")


def local(args: Namespace) -> None:
    rec = weights.load(args.edition)
    print("weights:")
    weights.cmd_download(rec, Namespace(edition=args.edition, names=[]))
    print("local R2:")
    engine.put_local([gguf_local(args.edition, g) for g in weights.published(rec, [], args.edition)])


def main() -> int:
    sys.stdout.reconfigure(line_buffering=True)  # keep our lines in order with subprocess output
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("cut", help="build, pin and upload an edition")
    s.add_argument("edition", help="the record's name, as in editions/<edition>.toml")
    s.add_argument("--local-only", action="store_true", help="only the app's local R2, not R2")
    s.add_argument("--update-env", action="store_true",
                   help="set VITE_EDITION to it in app/.env.deploy, for `npm run deploy`")
    s.add_argument("--force", action="store_true", help="build the engine from a tree with changes")
    s.set_defaults(run=cut, venv=True)
    s = sub.add_parser("local", help="the dev GGUF, downloaded, into the app's local R2")
    # A cut edition is put into the local R2 by `cut`.
    s.add_argument("edition", choices=["dev"])
    s.set_defaults(run=local, venv=False)
    args = p.parse_args()
    if args.venv and (code := weights.rerun_in_venv(__file__)) is not None:
        return code
    weights.hf_env()
    try:
        args.run(args)
    except (Failed, engine.Failed) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
