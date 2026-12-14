#!/usr/bin/env bash
# Fetch the VS Code themes that src/theme/builtin.rs is generated from.
#
# Usage: scripts/fetch-themes.sh [DEST]
#   DEST defaults to theme-data/ next to this crate (not committed).
#
# Then: python3 -I scripts/themes.py theme-data > src/theme/builtin.rs
#
# The themes come from Shiki's tm-themes collection at a pinned commit,
# which records each theme's upstream source and licence; its NOTICE file
# has the licence texts. Every file is checked against
# scripts/themes.sha256. Idempotent: when DEST already holds the pinned
# commit, nothing happens.
set -euo pipefail

# shikijs/textmate-grammars-themes, packages/tm-themes.
COMMIT="8f1828ebccc57930cf0adde9b35ae929584fe191"
BASE="https://raw.githubusercontent.com/shikijs/textmate-grammars-themes/$COMMIT/packages/tm-themes"
THEMES=(
  github-light-default github-dark-default
  github-light-high-contrast github-dark-high-contrast
  one-dark-pro solarized-light solarized-dark
)

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/theme-data}"
MARKER="$DEST/.pinned-commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "themes at $COMMIT already present in $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold the themes at $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/themes.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

fetch() {
  curl --fail --silent --show-error --location --retry 3 "$BASE/$1" -o "$tmp/$(basename "$1")"
}
for t in "${THEMES[@]}"; do
  fetch "themes/$t.json"
done
fetch NOTICE
fetch LICENSE
fetch index.js

(cd "$tmp" && shasum -a 256 -c --quiet "$CRATE_DIR/scripts/themes.sha256")

echo "$COMMIT" > "$tmp/.pinned-commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp" "$DEST"
trap - EXIT
echo "themes at $COMMIT fetched to $DEST (${#THEMES[@]} themes)"
