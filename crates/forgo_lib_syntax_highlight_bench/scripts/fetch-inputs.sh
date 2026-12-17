#!/usr/bin/env bash
# Fetch the real source files the benchmark highlights, at pinned commits
# and tags, into inputs/ (not committed), each checked by SHA-256 against
# scripts/inputs.sha256.
set -euo pipefail

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$CRATE_DIR/inputs"
mkdir -p "$DEST"

RUST=d30ea07ee5d385a84f8d64ec6bcad7e4030a7a90
JSON_BENCH=17b13dd2d7a5e5fdd5594e847077932f955b5e2b

FILES=(
  "vec.rs https://raw.githubusercontent.com/rust-lang/rust/$RUST/library/alloc/src/vec/mod.rs"
  "RELEASES.md https://raw.githubusercontent.com/rust-lang/rust/$RUST/RELEASES.md"
  "jquery.js https://code.jquery.com/jquery-3.7.1.js"
  "scanner.ts https://raw.githubusercontent.com/microsoft/TypeScript/v5.6.3/src/compiler/scanner.ts"
  "argparse.py https://raw.githubusercontent.com/python/cpython/v3.13.0/Lib/argparse.py"
  "server.go https://raw.githubusercontent.com/golang/go/go1.23.0/src/net/http/server.go"
  "bootstrap.css https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/css/bootstrap.css"
  "twitter.json https://raw.githubusercontent.com/serde-rs/json-benchmark/$JSON_BENCH/data/twitter.json"
  "jquery.min.js https://raw.githubusercontent.com/jquery/jquery-dist/3.7.1/dist/jquery.min.js"
  "bootstrap.min.css https://raw.githubusercontent.com/twbs/bootstrap/v5.3.3/dist/css/bootstrap.min.css"
)

sha() { shasum -a 256 "$1" | cut -d ' ' -f 1; }

for entry in "${FILES[@]}"; do
  read -r name url <<<"$entry"
  want="$(grep -E "^$name " "$CRATE_DIR/scripts/inputs.sha256" 2>/dev/null | cut -d ' ' -f 2 || true)"
  if [ -f "$DEST/$name" ] && [ -n "$want" ] && [ "$(sha "$DEST/$name")" = "$want" ]; then
    continue
  fi
  tmp="$(mktemp "${TMPDIR:-/tmp}/highlight-input.XXXXXX")"
  curl --fail --silent --show-error --location --retry 3 -A "forgo-bench-setup/0.1" "$url" -o "$tmp"
  got="$(sha "$tmp")"
  if [ -n "$want" ] && [ "$got" != "$want" ]; then
    rm -f "$tmp"
    echo "error: $name has SHA-256 $got, expected $want" >&2
    exit 1
  fi
  mv "$tmp" "$DEST/$name"
  [ -n "$want" ] || echo "$name $got (not yet in scripts/inputs.sha256)"
done
