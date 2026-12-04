#!/usr/bin/env bash
# Takes the README screenshots from the browser demo (npm run dev must be running).
# Usage: scripts/screenshots.sh [out-dir] [pages...]
set -euo pipefail
OUT="${1:-docs/screenshots}"; shift || true
PAGES=("$@")
[ ${#PAGES[@]} -eq 0 ] && PAGES=(overview hardware software settings security performance devices disks services users events tasks registry remote protection tools)
EDGE="${EDGE:-/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe}"
command -v google-chrome >/dev/null 2>&1 && [ ! -x "$EDGE" ] && EDGE=google-chrome
mkdir -p "$OUT"
OUT_ABS="$(cd "$OUT" && pwd -W 2>/dev/null || pwd)"
for p in "${PAGES[@]}"; do
  "$EDGE" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
    --window-size=1600,940 --virtual-time-budget=6000 --user-data-dir="${TMPDIR:-/tmp}/navarch-shot-$p-$$" \
    --screenshot="$OUT_ABS/$p.png" "http://127.0.0.1:5173/?theme=${THEME:-dark}#/$p" >/dev/null 2>&1
  echo "saved $OUT/$p.png"
done
