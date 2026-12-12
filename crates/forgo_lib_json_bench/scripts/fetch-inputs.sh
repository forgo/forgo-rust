#!/usr/bin/env bash
# Fetch the standard JSON benchmark files the report measures, at a pinned
# commit of serde-rs/json-benchmark (the files nativejson-benchmark made
# standard: twitter.json, citm_catalog.json, canada.json).
#
# Usage: scripts/fetch-inputs.sh
#
# Files go to inputs/ next to this crate (not committed). Each is checked
# against its SHA-256 in inputs.sha256; existing files that match are kept.
set -euo pipefail

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$CRATE_DIR/inputs"
mkdir -p "$DEST"

BENCH=17b13dd2d7a5e5fdd5594e847077932f955b5e2b

# name  url
FILES=(
  "twitter.json https://raw.githubusercontent.com/serde-rs/json-benchmark/$BENCH/data/twitter.json"
  "citm_catalog.json https://raw.githubusercontent.com/serde-rs/json-benchmark/$BENCH/data/citm_catalog.json"
  "canada.json https://raw.githubusercontent.com/serde-rs/json-benchmark/$BENCH/data/canada.json"
)

sha() { shasum -a 256 "$1" | cut -d ' ' -f 1; }

for entry in "${FILES[@]}"; do
  read -r name url <<<"$entry"
  want="$(grep -E "^$name " "$CRATE_DIR/scripts/inputs.sha256" | cut -d ' ' -f 2 || true)"
  if [ -f "$DEST/$name" ] && [ -n "$want" ] && [ "$(sha "$DEST/$name")" = "$want" ]; then
    continue
  fi
  tmp="$(mktemp "${TMPDIR:-/tmp}/json-input.XXXXXX")"
  curl --fail --silent --show-error --location --retry 3 -A "forgo-bench-setup/0.1" "$url" -o "$tmp"
  got="$(sha "$tmp")"
  if [ -n "$want" ] && [ "$got" != "$want" ]; then
    rm -f "$tmp"
    echo "error: $name has SHA-256 $got, expected $want" >&2
    exit 1
  fi
  mv "$tmp" "$DEST/$name"
  echo "fetched $name ($got)"
done
