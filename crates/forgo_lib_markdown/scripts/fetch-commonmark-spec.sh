#!/usr/bin/env bash
# Fetch the pinned CommonMark spec used by tests/commonmark_spec.rs.
#
# Usage: scripts/fetch-commonmark-spec.sh [DEST]
#   DEST defaults to tests/commonmark-spec-data next to this crate.
#
# The spec is downloaded as the source archive of the pinned commit (no
# nested git checkout), and only spec.txt (its examples are the tests) and
# the license are kept. Idempotent: when DEST already holds the pinned
# commit, nothing happens.
set -euo pipefail

# commonmark/commonmark-spec, tag 0.31.2.
COMMIT="9103e341a973013013bb1a80e13567007c5cef6f"
ARCHIVE_URL="https://codeload.github.com/commonmark/commonmark-spec/tar.gz/$COMMIT"
EXPECTED_EXAMPLES=652

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/tests/commonmark-spec-data}"
MARKER="$DEST/.pinned-commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "CommonMark spec $COMMIT already present at $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold CommonMark spec $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/commonmark-spec.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

curl --fail --silent --show-error --location --retry 3 "$ARCHIVE_URL" -o "$tmp/spec.tar.gz"
mkdir "$tmp/src"
tar -xzf "$tmp/spec.tar.gz" -C "$tmp/src" --strip-components=1

examples="$(grep -c '^```````````````````````````````` example$' "$tmp/src/spec.txt" || true)"
if [ "$examples" != "$EXPECTED_EXAMPLES" ]; then
  echo "error: expected $EXPECTED_EXAMPLES examples in spec.txt, found $examples." >&2
  exit 1
fi

mkdir "$tmp/data"
cp "$tmp/src/spec.txt" "$tmp/data/spec.txt"
cp "$tmp/src/LICENSE" "$tmp/data/LICENSE"
echo "$COMMIT" > "$tmp/data/.pinned-commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp/data" "$DEST"
echo "CommonMark spec $COMMIT fetched to $DEST ($EXPECTED_EXAMPLES examples)"
