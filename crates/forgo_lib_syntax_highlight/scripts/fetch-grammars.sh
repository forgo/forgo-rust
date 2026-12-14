#!/usr/bin/env bash
# Fetch VS Code's built-in TextMate grammars, which the regex engine's
# tests compile (and, later, the textmate backend runs).
#
# Usage: scripts/fetch-grammars.sh [DEST]
#   DEST defaults to grammar-data/ next to this crate (not committed).
#
# The files listed in scripts/grammars.sha256 are fetched from
# microsoft/vscode at the pinned commit (release 1.150.0) and checked
# against their SHA-256, with VS Code's licence. Idempotent: when DEST
# already holds the pinned commit, nothing happens.
set -euo pipefail

COMMIT="c1c08d4bc39acf595a956a93846b9cd257d466af"
BASE="https://raw.githubusercontent.com/microsoft/vscode/$COMMIT"

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/grammar-data}"
MARKER="$DEST/.pinned-commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "VS Code grammars at $COMMIT already present in $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold the grammars at $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/grammars.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

count=0
while read -r _ path; do
  mkdir -p "$tmp/$(dirname "$path")"
  curl --fail --silent --show-error --location --retry 3 "$BASE/$path" -o "$tmp/$path"
  count=$((count + 1))
done < "$CRATE_DIR/scripts/grammars.sha256"
(cd "$tmp" && shasum -a 256 -c --quiet "$CRATE_DIR/scripts/grammars.sha256")
curl --fail --silent --show-error --location --retry 3 "$BASE/LICENSE.txt" -o "$tmp/LICENSE.txt"

echo "$COMMIT" > "$tmp/.pinned-commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp" "$DEST"
trap - EXIT
echo "$count VS Code grammars at $COMMIT fetched to $DEST"
