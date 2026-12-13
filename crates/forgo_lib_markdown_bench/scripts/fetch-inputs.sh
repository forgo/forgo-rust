#!/usr/bin/env bash
# Fetch the real Markdown files the report measures, at pinned commits:
# Rust's release notes (RELEASES.md, rust-lang/rust, MIT or Apache-2.0)
# and the awesome-rust README (rust-unofficial/awesome-rust, CC0-1.0).
# The CommonMark spec, the third, comes from forgo_lib_markdown's
# scripts/fetch-commonmark-spec.sh.
#
# Usage: scripts/fetch-inputs.sh
#
# Files go to inputs/ next to this crate (not committed). Each is checked
# against its SHA-256 in inputs.sha256; existing files that match are kept.
set -euo pipefail

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$CRATE_DIR/inputs"
mkdir -p "$DEST"

RUST=d30ea07ee5d385a84f8d64ec6bcad7e4030a7a90
AWESOME=962b157335994dc48e5146994e0e10c8f050f362

# name  url
FILES=(
  "RELEASES.md https://raw.githubusercontent.com/rust-lang/rust/$RUST/RELEASES.md"
  "awesome-rust.md https://raw.githubusercontent.com/rust-unofficial/awesome-rust/$AWESOME/README.md"
)

sha() { shasum -a 256 "$1" | cut -d ' ' -f 1; }

for entry in "${FILES[@]}"; do
  read -r name url <<<"$entry"
  want="$(grep -E "^$name " "$CRATE_DIR/scripts/inputs.sha256" | cut -d ' ' -f 2 || true)"
  if [ -f "$DEST/$name" ] && [ -n "$want" ] && [ "$(sha "$DEST/$name")" = "$want" ]; then
    continue
  fi
  tmp="$(mktemp "${TMPDIR:-/tmp}/markdown-input.XXXXXX")"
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
