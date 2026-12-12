#!/usr/bin/env bash
# Fetch the pinned JSONTestSuite used by tests/json_test_suite.rs.
#
# Usage: scripts/fetch-json-test-suite.sh [DEST]
#   DEST defaults to tests/json-test-suite-data next to this crate.
#
# The suite is downloaded as the source archive of the pinned commit (no
# nested git checkout), and only its test_parsing/ directory is kept.
# Idempotent: when DEST already holds the pinned commit, nothing happens.
set -euo pipefail

COMMIT="1ef36fa01286573e846ac449e8683f8833c5b26a"
ARCHIVE_URL="https://codeload.github.com/nst/JSONTestSuite/tar.gz/$COMMIT"
# Cases that must be accepted (y_), rejected (n_), or either (i_).
EXPECTED_Y=95
EXPECTED_N=188
EXPECTED_I=35

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/tests/json-test-suite-data}"
MARKER="$DEST/.pinned-commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "JSONTestSuite $COMMIT already present at $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold JSONTestSuite $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/json-test-suite.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

curl --fail --silent --show-error --location --retry 3 "$ARCHIVE_URL" -o "$tmp/suite.tar.gz"
mkdir "$tmp/src"
tar -xzf "$tmp/suite.tar.gz" -C "$tmp/src" --strip-components=1

count() { find "$tmp/src/test_parsing" -name "$1_*.json" | wc -l | tr -d ' '; }
if [ "$(count y)" != "$EXPECTED_Y" ] || [ "$(count n)" != "$EXPECTED_N" ] || [ "$(count i)" != "$EXPECTED_I" ]; then
  echo "error: expected $EXPECTED_Y / $EXPECTED_N / $EXPECTED_I cases, found $(count y) / $(count n) / $(count i)." >&2
  exit 1
fi

mkdir "$tmp/data"
mv "$tmp/src/test_parsing" "$tmp/data/test_parsing"
cp "$tmp/src/LICENSE" "$tmp/data/LICENSE"
echo "$COMMIT" > "$tmp/data/.pinned-commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp/data" "$DEST"
echo "JSONTestSuite $COMMIT fetched to $DEST ($EXPECTED_Y accepted, $EXPECTED_N rejected, $EXPECTED_I either)"
