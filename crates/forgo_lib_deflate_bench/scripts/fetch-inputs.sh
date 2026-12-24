#!/usr/bin/env bash
# Fetch the Silesia corpus files the report measures (dickens, xml, samba,
# ooffice, mr, x-ray), from the corpus's home at Silesian University of
# Technology. The archive has been unchanged since 2003.
#
# Usage: scripts/fetch-inputs.sh
#
# Files go to inputs/ next to this crate (not committed). The archive and
# each file are checked against their SHA-256 in inputs.sha256; files that
# already match are kept.
set -euo pipefail

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$CRATE_DIR/inputs"
SUMS="$CRATE_DIR/scripts/inputs.sha256"
URL="https://sun.aei.polsl.pl//~sdeor/corpus/silesia.zip"
FILES=(dickens xml samba ooffice mr x-ray)
mkdir -p "$DEST"

sha() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
want() { grep -E "^$1 " "$SUMS" | cut -d ' ' -f 2; }

missing=()
for f in "${FILES[@]}"; do
  if [ ! -f "$DEST/$f" ] || [ "$(sha "$DEST/$f")" != "$(want "$f")" ]; then
    missing+=("$f")
  fi
done
if [ ${#missing[@]} -eq 0 ]; then
  echo "Silesia inputs already present in $DEST"
  exit 0
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/silesia.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
curl --fail --silent --show-error --location --retry 3 -A "forgo-bench-setup/0.1" "$URL" -o "$tmp/silesia.zip"
got="$(sha "$tmp/silesia.zip")"
if [ "$got" != "$(want silesia.zip)" ]; then
  echo "error: silesia.zip has SHA-256 $got, expected $(want silesia.zip)" >&2
  exit 1
fi
unzip -q -o "$tmp/silesia.zip" "${missing[@]}" -d "$tmp"
for f in "${missing[@]}"; do
  got="$(sha "$tmp/$f")"
  if [ "$got" != "$(want "$f")" ]; then
    echo "error: $f has SHA-256 $got, expected $(want "$f")" >&2
    exit 1
  fi
  mv "$tmp/$f" "$DEST/$f"
  echo "fetched $f ($got)"
done
