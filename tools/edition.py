#!/usr/bin/env python3
"""Cut an edition: everything its record pins, built, checked and put into R2, in one command.

    python tools/edition.py cut EDITION [--local-only] [--update-env] [--force]

EDITION's record, editions/<EDITION>.toml, is written by hand first, with no [engine] table:
the sources, llama.cpp, commands and GGUFs, exactly one of them published. `cut` then:

1. builds and checks the published GGUF, with its inputs (tools/weights.py build);
2. makes the golden engine build (tools/engine.py's build, into .cache/engine/<EDITION>/) from a
   clean git tree, and appends its hash and commit to the record as [engine]
   (docs/decisions/0047-engine-wasm-and-glue-per-edition.md);
3. puts the GGUF and the engine into the app's local R2, for `npm run preview`;
4. fetches the GGUF's source and uploads the GGUF, its license and the source's files, and the
   engine's `.wasm` and glue, to R2 (skipped with --local-only);
5. with --update-env, names EDITION in app/.env.deploy, the edition `npm run deploy` serves.

A record that already pins an engine (a cut that stopped partway) reuses that build from
.cache/engine/<EDITION>/ and never rebuilds it: a pinned hash never changes
(docs/decisions/0048-deployed-site-on-v1-rc-editions.md). Every step is skipped or checked when
already done, so running it again is safe. --force builds the engine from a tree with changes,
recording the commit as `<sha>-dirty`. Why one command: docs/decisions/0053-one-command-cuts-an-edition.md.

Runs in tools/.venv, like weights.py (it reruns itself there); R2's keys as for weights.py upload.
"""

import argparse
import subprocess
import sys
from argparse import Namespace

import engine
import weights
from weights import Failed, Upload

ROOT = weights.ROOT
DEPLOY_ENV = ROOT / "app" / ".env.deploy"
DEPLOY_VAR = "VITE_EDITION"


def git(*args: str) -> str:
    result = subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True)
    if result.returncode != 0:
        raise Failed(f"git {args[0]} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def commit(force: bool) -> str:
    """HEAD, refusing a tree with changes (untracked files included) unless forced."""
    head = git("rev-parse", "HEAD")
    if not git("status", "--porcelain"):
        return head
    if not force:
        raise Failed("the git tree has changes: cut from a clean commit, or pass --force")
    return f"{head}-dirty"


def check_record(edition: str, rec: dict) -> dict:
    """The record's one published GGUF: the app loads exactly one."""
    if edition == "dev":
        raise Failed("dev is never cut: it stays local (tools/engine.py build)")
    published = weights.published(rec, [], edition)
    if len(published) != 1:
        raise Failed(f"{edition} publishes {len(published)} GGUFs; the app loads exactly one")
    return published[0]


def build_and_pin(edition: str, built_from: str) -> str:
    """Makes the golden engine build and appends it to the record as [engine], as text, so the
    record's comments and layout stay as written. Its hash."""
    print("engine:")
    engine_hash = engine.build(edition)
    path = weights.record_path(edition)
    text = path.read_text(encoding="utf-8").rstrip("\n")
    path.write_text(
        f"{text}\n\n"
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
    rec = weights.load(edition)
    gguf = check_record(edition, rec)
    pinned = rec.get("engine")
    # Before the long steps, and only when the engine is still to be built.
    built_from = pinned["commit"] if pinned else commit(args.force)

    print("weights:")
    weights.build(rec, [gguf["name"]])
    if pinned:
        engine_hash = pinned["sha256"]
        check_pinned(edition, engine_hash)
    else:
        engine_hash = build_and_pin(edition, built_from)

    print("local R2:")
    engine.put_local([(key, path, engine.CONTENT_TYPES[path.suffix])
                      for key, path in engine.objects(edition, engine_hash)]
                     + [(weights.public_key(edition, gguf, "gguf"), weights.gguf_path(gguf["name"]),
                         "application/octet-stream")])

    if not args.local_only:
        print("R2:")
        weights.fetch(rec)  # the source's files, archived with the GGUF
        weights.put_r2(weights.uploads(rec, edition) + engine_uploads(edition, engine_hash, built_from))
    if args.update_env:
        engine.set_env(DEPLOY_ENV, DEPLOY_VAR, edition)
        print(f"env: {DEPLOY_VAR}={edition} in {DEPLOY_ENV.relative_to(ROOT).as_posix()}")
    print(f"{edition}: cut, engine {engine_hash}")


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
    args = p.parse_args()
    if (code := weights.rerun_in_venv(__file__)) is not None:
        return code
    weights.hf_env()
    try:
        cut(args)
    except (Failed, engine.Failed) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
