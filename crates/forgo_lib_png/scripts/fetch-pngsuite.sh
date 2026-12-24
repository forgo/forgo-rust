#!/usr/bin/env bash
# Fetch PngSuite (Willem van Schaik's PNG test images, 2017-07-19 release)
# used by tests/pngsuite.rs.
#
# Usage: scripts/fetch-pngsuite.sh [DEST]
#   DEST defaults to tests/pngsuite-data next to this crate.
#
# The archive is checked against its SHA-256 and must hold 176 images.
# Idempotent: when DEST already holds this release, nothing happens.
set -euo pipefail

URL="http://www.schaik.com/pngsuite/PngSuite-2017jul19.tgz"
SHA256="0294b244c95a8342c01b00010cf34abdcabc7c6a34fd0fe1bd963917537bfdc8"
EXPECTED_IMAGES=176

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/tests/pngsuite-data}"
MARKER="$DEST/.sha256"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$SHA256" ]; then
  echo "PngSuite already present at $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold this PngSuite release; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/pngsuite.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

curl --fail --silent --show-error --location --retry 3 "$URL" -o "$tmp/suite.tgz"
got="$(shasum -a 256 "$tmp/suite.tgz" | cut -d ' ' -f 1)"
if [ "$got" != "$SHA256" ]; then
  echo "error: the archive has SHA-256 $got, expected $SHA256" >&2
  exit 1
fi
mkdir "$tmp/data"
tar -xzf "$tmp/suite.tgz" -C "$tmp/data"
found="$(find "$tmp/data" -maxdepth 1 -name '*.png' | wc -l | tr -d ' ')"
if [ "$found" != "$EXPECTED_IMAGES" ]; then
  echo "error: expected $EXPECTED_IMAGES images, found $found" >&2
  exit 1
fi
echo "$SHA256" > "$tmp/data/.sha256"
mkdir -p "$(dirname "$DEST")"
mv "$tmp/data" "$DEST"
echo "PngSuite fetched to $DEST"
