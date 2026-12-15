#!/bin/sh
# Runs tests/browser/index.html in a headless Chrome (or Chromium) against
# the built package (scripts/build.sh), served over HTTP, and checks the
# result it writes. Skipped without a browser, unless BROWSER_REQUIRED=1.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
chrome="${CHROME:-}"
for c in google-chrome google-chrome-stable chromium chromium-browser; do
    [ -n "$chrome" ] && break
    chrome=$(command -v "$c" || true)
done
if [ -z "$chrome" ]; then
    [ -n "${BROWSER_REQUIRED:-}" ] && { echo "no browser found (set CHROME)"; exit 1; }
    echo "skipped: no headless browser (set CHROME to one)"
    exit 0
fi
port=$((20000 + $$ % 10000))
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$here" >/dev/null 2>&1 &
server=$!
trap 'kill $server' EXIT
sleep 1
dom=$("$chrome" --headless=new --disable-gpu --no-sandbox --virtual-time-budget=10000 \
    --dump-dom "http://127.0.0.1:$port/tests/browser/index.html" 2>/dev/null)
result=$(printf '%s' "$dom" | sed -n 's/.*<pre id="result">\([^<]*\)<.*/\1/p')
echo "browser: $result"
[ "$result" = "ALL PASSED" ]
