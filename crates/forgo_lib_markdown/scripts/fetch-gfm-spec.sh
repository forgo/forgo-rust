#!/usr/bin/env bash
# Fetch the pinned GitHub Flavored Markdown tests used by tests/gfm_spec.rs:
# cmark-gfm's test/spec.txt (the GFM spec; its extension examples) and
# test/extensions.txt.
#
# Usage: scripts/fetch-gfm-spec.sh [DEST]
#   DEST defaults to tests/gfm-spec-data next to this crate.
#
# The tests are downloaded as the source archive of the pinned commit (no
# nested git checkout), and only those two files and the license are kept.
# Idempotent: when DEST already holds the pinned commit, nothing happens.
set -euo pipefail

# github/cmark-gfm, tag 0.29.0.gfm.14.
COMMIT="7fe8904ee31fa24b772ae565c4908b1394850de6"
ARCHIVE_URL="https://codeload.github.com/github/cmark-gfm/tar.gz/$COMMIT"
EXPECTED_SPEC=672
EXPECTED_EXTENSIONS=30

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/tests/gfm-spec-data}"
MARKER="$DEST/.pinned-commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "cmark-gfm tests $COMMIT already present at $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold cmark-gfm tests $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/gfm-spec.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

curl --fail --silent --show-error --location --retry 3 "$ARCHIVE_URL" -o "$tmp/gfm.tar.gz"
mkdir "$tmp/src"
tar -xzf "$tmp/gfm.tar.gz" -C "$tmp/src" --strip-components=1

count() { grep -c '^```````````````````````````````` example' "$1" || true; }
if [ "$(count "$tmp/src/test/spec.txt")" != "$EXPECTED_SPEC" ] ||
  [ "$(count "$tmp/src/test/extensions.txt")" != "$EXPECTED_EXTENSIONS" ]; then
  echo "error: expected $EXPECTED_SPEC and $EXPECTED_EXTENSIONS examples, found" \
    "$(count "$tmp/src/test/spec.txt") and $(count "$tmp/src/test/extensions.txt")." >&2
  exit 1
fi

mkdir "$tmp/data"
cp "$tmp/src/test/spec.txt" "$tmp/data/spec.txt"
cp "$tmp/src/test/extensions.txt" "$tmp/data/extensions.txt"
cp "$tmp/src/COPYING" "$tmp/data/COPYING"
echo "$COMMIT" > "$tmp/data/.pinned-commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp/data" "$DEST"
echo "cmark-gfm tests $COMMIT fetched to $DEST ($EXPECTED_SPEC + $EXPECTED_EXTENSIONS examples)"
