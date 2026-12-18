#!/usr/bin/env bash
# Fetch what the tests take from VS Code: its built-in TextMate grammars
# and the extensions' package.json files that contribute them (languages,
# injections), the languages' configurations (language-configuration.json:
# comments, brackets, indentation and folding rules), its colorize tests
# (fixtures, and the tokens and colours VS Code gives them), and its default
# themes.
#
# Usage: scripts/fetch-vscode.sh [DEST]
#   DEST defaults to vscode-data/ next to this crate (not committed).
#
# The files listed in scripts/vscode.sha256 are fetched from
# microsoft/vscode at the pinned commit (release 1.150.0) and checked
# against their SHA-256, with VS Code's licence. Idempotent: when DEST
# already holds the pinned commit, nothing happens.
set -euo pipefail

COMMIT="c1c08d4bc39acf595a956a93846b9cd257d466af"
BASE="https://raw.githubusercontent.com/microsoft/vscode/$COMMIT"

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/vscode-data}"
MARKER="$DEST/.pinned-commit"

if [ -f "$MARKER" ] && [ "$(cat "$MARKER")" = "$COMMIT" ]; then
  echo "VS Code files at $COMMIT already present in $DEST"
  exit 0
fi

if [ -e "$DEST" ]; then
  echo "error: $DEST exists but does not hold VS Code's files at $COMMIT; remove it first." >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/vscode-data.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

# Paths follow the 64-character hash and two spaces; some have spaces.
cut -c67- "$CRATE_DIR/scripts/vscode.sha256" | while IFS= read -r path; do
  mkdir -p "$tmp/$(dirname "$path")"
  printf '%s\0' "$path"
done | (cd "$tmp" && xargs -0 -P 8 -I{} sh -c '
  url="$0/$(printf "%s" "$1" | sed "s/ /%20/g; s/(/%28/g; s/)/%29/g")"
  curl --fail --silent --show-error --location --retry 3 "$url" -o "$1"
' "$BASE" {})
(cd "$tmp" && shasum -a 256 -c --quiet "$CRATE_DIR/scripts/vscode.sha256")
curl --fail --silent --show-error --location --retry 3 "$BASE/LICENSE.txt" -o "$tmp/LICENSE.txt"

echo "$COMMIT" > "$tmp/.pinned-commit"
mkdir -p "$(dirname "$DEST")"
mv "$tmp" "$DEST"
trap - EXIT
echo "$(wc -l < "$CRATE_DIR/scripts/vscode.sha256" | tr -d ' ') VS Code files at $COMMIT fetched to $DEST"
