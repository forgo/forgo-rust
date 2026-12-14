#!/usr/bin/env bash
# Fetch Oniguruma's UTF-8 tests, which src/regex/tests.rs runs.
#
# Usage: scripts/fetch-oniguruma-tests.sh [DEST]
#   DEST defaults to tests/oniguruma-data next to this crate (not
#   committed; BSD-2-Clause).
#
# Only test/test_utf8.c and the licence (COPYING) are kept, checked
# against their SHA-256. Idempotent: when DEST already holds the pinned
# commit, nothing happens.
set -euo pipefail

# kkos/oniguruma, tag v6.9.8: the version vscode-oniguruma bundles.
COMMIT="08d36110c5670c815ad6d6f969e578049d209080"
BASE="https://raw.githubusercontent.com/kkos/oniguruma/$COMMIT"
TEST_SHA256="7a34267137c3d80f3f26b851d19a18b38e9517e1e4531747aabb836c49c3eed1"
COPYING_SHA256="70ba5469ea0bab6e18a32d7009068f996503168d27be57747e08da34337ff26f"

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/tests/oniguruma-data}"
MARKER="$DEST/.pinned-commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "Oniguruma tests at $COMMIT already present in $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold Oniguruma's tests at $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/oniguruma-tests.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

curl --fail --silent --show-error --location --retry 3 "$BASE/test/test_utf8.c" -o "$tmp/test_utf8.c"
curl --fail --silent --show-error --location --retry 3 "$BASE/COPYING" -o "$tmp/COPYING"
echo "$TEST_SHA256  test_utf8.c" > "$tmp/sums"
echo "$COPYING_SHA256  COPYING" >> "$tmp/sums"
(cd "$tmp" && shasum -a 256 -c --quiet sums && rm sums)

echo "$COMMIT" > "$tmp/.pinned-commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp" "$DEST"
trap - EXIT
echo "Oniguruma tests at $COMMIT fetched to $DEST"
