#!/usr/bin/env bash
# Fetch Wycheproof's XChaCha20-Poly1305 test vectors (C2SP/wycheproof, at a
# pinned commit) used by tests/wycheproof.rs.
#
# Usage: scripts/fetch-wycheproof.sh [DEST]
#   DEST defaults to tests/wycheproof-data next to this crate.
#
# Each file is checked against its SHA-256. Idempotent: when DEST already
# holds these files, nothing happens.
set -euo pipefail

COMMIT="cb2308fa39a7451e03405ef4796d62dc9924d82d"
BASE="https://raw.githubusercontent.com/C2SP/wycheproof/$COMMIT/testvectors_v1"
FILES=(
  "xchacha20_poly1305_test.json a79de072571b90eb40c3a63ce0c7f75dcb4b62323c8870228e1f61dcc61d63a9"
)

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/tests/wycheproof-data}"
MARKER="$DEST/.commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "Wycheproof already present at $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold Wycheproof at $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/wycheproof.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/data"
for entry in "${FILES[@]}"; do
  read -r name sha <<<"$entry"
  curl --fail --silent --show-error --location --retry 3 "$BASE/$name" -o "$tmp/data/$name"
  got="$(shasum -a 256 "$tmp/data/$name" | cut -d ' ' -f 1)"
  if [ "$got" != "$sha" ]; then
    echo "error: $name has SHA-256 $got, expected $sha" >&2
    exit 1
  fi
done
echo "$COMMIT" > "$tmp/data/.commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp/data" "$DEST"
echo "Wycheproof fetched to $DEST"
