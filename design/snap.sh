#!/usr/bin/env bash
# Regenerates design/snaps/ from design/reference.html with headless Edge (or Chrome).
# Needs the static server running in the repo root: python -m http.server 8765 --bind 127.0.0.1
# Usage: design/snap.sh            (from the repo root, in Git Bash or any POSIX shell)
set -euo pipefail
cd "$(dirname "$0")"
BASE=${BASE:-http://localhost:8765/design}
BROWSER=${BROWSER:-}
for b in "$BROWSER" "/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" \
         "/c/Program Files/Google/Chrome/Application/chrome.exe" "$(command -v chromium || true)" "$(command -v google-chrome || true)"; do
  [ -n "$b" ] && [ -x "$b" ] && BROWSER=$b && break
done
[ -x "$BROWSER" ] || { echo "no Edge/Chrome found; set BROWSER=" >&2; exit 1; }
curl -sf "$BASE/reference.html" >/dev/null || { echo "server not reachable at $BASE" >&2; exit 1; }
PROFILE=$(mktemp -d)
winpath() { command -v cygpath >/dev/null && cygpath -w "$1" || echo "$1"; }
shot() { # shot <WxH> <file> <url>
  "$BROWSER" --headless=new --disable-gpu --hide-scrollbars --window-size="${1/x/,}" --virtual-time-budget=4000 \
    --user-data-dir="$(winpath "$PROFILE")" --screenshot="$(winpath "$PWD/snaps/$2.png")" "$3" 2>/dev/null
  echo "snaps/$2.png"
}
rm -rf snaps && mkdir -p snaps
# every state on a laptop-sized desktop window
for s in home loading retrieving page stopped end limit find help selftest error; do
  shot 1536x730 "state-$s" "$BASE/reference.html#state=$s&clean"
done
# the page layout at other window sizes
for sz in 1920x960 2560x1310 1280x720; do shot "$sz" "size-$sz" "$BASE/reference.html#state=page&clean"; done
# settings
shot 1536x730 "look-green" "$BASE/reference.html#state=page&phos=green&clean"
shot 1536x730 "look-plex" "$BASE/reference.html#state=page&font=plex&clean"
shot 1536x730 "hover-swap" "$BASE/reference.html#state=page&hover=swap&hoverkey=RANDOM&clean"
shot 1536x730 "hover-invert" "$BASE/reference.html#state=page&hover=invert&hoverkey=RANDOM&clean"
shot 1536x730 "hover-outline" "$BASE/reference.html#state=page&hover=outline&hoverkey=RANDOM&clean"
shot 1536x730 "look-bare" "$BASE/reference.html#state=page&fx=&clean"
# phones and a tablet
for s in page retrieving home find; do shot 2620x2140 "devices-$s" "$BASE/devices.html?hash=state=$s%26clean"; done
shot 1700x940 "devices-sheet" "$BASE/devices.html?hash=state=page%26clean%26sheet"
rm -rf "$PROFILE"
