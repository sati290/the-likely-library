#!/usr/bin/env python3
"""Set up the R2 buckets that hold the editions' weights and their sources.

    python tools/cloudflare.py

Creates what's missing and sets the rest, so running it again changes nothing: the public bucket
with its r2.dev URL on, the private archive with its r2.dev URL off, and a lock on each that stops
anything under its prefix being overwritten or deleted, ever. Keys are hash-named, so a correct
upload never needs to overwrite. Run it by hand, once before the first upload, and again only if
the settings below change. It doesn't check for changes made in the dashboard: it just sets them
back.

Access comes from wrangler's login (`wrangler login`, read with `wrangler auth token`), or from
CLOUDFLARE_API_TOKEN if set (an account token with Workers R2 Storage: Edit). The account is
CLOUDFLARE_ACCOUNT_ID, or the only one the token can see. Standard library only, so any Python
3.11+ runs it; wrangler is needed only for its login. The Worker, its R2 binding and the custom
domain belong to wrangler's config (Phase 2.5).
"""

import json
import os
import shutil
import subprocess
import sys
import urllib.error
import urllib.request

API = "https://api.cloudflare.com/client/v4"

# name: (r2.dev URL on, locked prefix)
BUCKETS = {
    "likely-editions": (True, "editions/"),  # editions/<edition>/<sha256>.<ext>, served to everyone
    "likely-sources": (False, "sources/"),  # sources/<sha256>, the safetensors the GGUFs come from
}


class Failed(Exception):
    pass


def wrangler_token() -> str:
    """The token wrangler uses: its login's, refreshed if expired."""
    if shutil.which("wrangler"):
        command = [shutil.which("wrangler")]
    elif shutil.which("npx"):
        command = [shutil.which("npx"), "--no-install", "wrangler"]
    else:
        raise Failed("no CLOUDFLARE_API_TOKEN, and no wrangler to read a login from")
    run = subprocess.run(command + ["auth", "token", "--json"], capture_output=True, text=True)
    try:
        credential = json.loads(run.stdout)
    except ValueError:
        credential = {}
    if run.returncode or credential.get("type") not in ("oauth", "api_token"):
        detail = run.stderr.strip()
        raise Failed("no Cloudflare login: run `wrangler login` or set CLOUDFLARE_API_TOKEN"
                     + (f"\n{detail}" if detail else ""))
    return credential["token"]


def request(token: str, method: str, path: str, body: dict | None = None):
    """Calls the API; returns the result, or None on 404."""
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(API + path, data=data, method=method, headers={
        "Authorization": f"Bearer {token}",
        "Content-Type": "application/json",
        "User-Agent": "likely-library-tools",
    })
    try:
        with urllib.request.urlopen(req) as response:
            return json.load(response)["result"]
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        try:
            errors = json.load(e)["errors"]
            detail = "; ".join(f"{x['code']}: {x['message']}" for x in errors)
        except (ValueError, KeyError, TypeError):
            detail = e.reason
        raise Failed(f"{method} {path}: HTTP {e.code}: {detail}") from None


def account_id(token: str) -> str:
    if os.environ.get("CLOUDFLARE_ACCOUNT_ID"):
        return os.environ["CLOUDFLARE_ACCOUNT_ID"]
    accounts = request(token, "GET", "/accounts") or []
    if len(accounts) != 1:
        names = ", ".join(f"{a['name']} ({a['id']})" for a in accounts)
        raise Failed(f"set CLOUDFLARE_ACCOUNT_ID: the login sees {len(accounts)} accounts: {names}")
    return accounts[0]["id"]


def set_up(token: str, account: str, name: str, public: bool, locked: str) -> None:
    bucket = f"/accounts/{account}/r2/buckets/{name}"
    if request(token, "GET", bucket) is None:
        request(token, "POST", f"/accounts/{account}/r2/buckets", {"name": name})
        print(f"{name}: created")
    else:
        print(f"{name}: exists")

    dev = request(token, "PUT", f"{bucket}/domains/managed", {"enabled": public})
    print(f"{name}: r2.dev " + (f"on: https://{dev['domain']}" if public else "off"))

    # Replaces the bucket's whole rule set, so this is the only rule.
    rule = {"id": "immutable", "enabled": True, "prefix": locked,
            "condition": {"type": "Indefinite"}}
    request(token, "PUT", f"{bucket}/lock", {"rules": [rule]})
    print(f"{name}: {locked} locked")


def main() -> int:
    if len(sys.argv) > 1:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    try:
        token = os.environ.get("CLOUDFLARE_API_TOKEN") or wrangler_token()
        account = account_id(token)
        for name, (public, locked) in BUCKETS.items():
            set_up(token, account, name, public, locked)
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
