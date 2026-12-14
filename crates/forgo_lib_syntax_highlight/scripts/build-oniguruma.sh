#!/usr/bin/env bash
# Build the real Oniguruma 6.9.8 (the version vscode-oniguruma bundles) and
# scripts/oniguruma-oracle.c, for src/regex/tests.rs to compare the regex
# engine with: every pattern of VS Code's grammars, compiled and searched
# by both. Needs a C compiler.
#
# Usage: scripts/build-oniguruma.sh [DEST]
#   DEST defaults to the workspace's target/oniguruma-6.9.8; the oracle is
#   DEST/oracle. Idempotent.
set -euo pipefail

COMMIT="08d36110c5670c815ad6d6f969e578049d209080"
ARCHIVE_URL="https://codeload.github.com/kkos/oniguruma/tar.gz/$COMMIT"
ARCHIVE_SHA256="197bdc01b6e71245ca95e652827fe53c4b1532a4175870f62157b5f909fa0e6f"

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$CRATE_DIR/../../target/oniguruma-6.9.8}"
CC="${CC:-cc}"

if [ -x "$DEST/oracle" ] && [ "$(cat "$DEST/.pinned-commit" 2>/dev/null)" = "$COMMIT" ] \
  && cmp -s "$CRATE_DIR/scripts/oniguruma-oracle.c" "$DEST/oniguruma-oracle.c"; then
  echo "Oniguruma oracle at $COMMIT already built: $DEST/oracle"
  exit 0
fi

rm -rf "$DEST"
mkdir -p "$DEST/src"
curl --fail --silent --show-error --location --retry 3 "$ARCHIVE_URL" -o "$DEST/onig.tar.gz"
echo "$ARCHIVE_SHA256  $DEST/onig.tar.gz" | shasum -a 256 -c --quiet
tar -xzf "$DEST/onig.tar.gz" -C "$DEST/src" --strip-components=1

cat > "$DEST/src/src/config.h" <<'H'
#define HAVE_ALLOCA 1
#define HAVE_ALLOCA_H 1
#define HAVE_STDINT_H 1
#define HAVE_SYS_TIMES_H 1
#define HAVE_SYS_TIME_H 1
#define HAVE_SYS_TYPES_H 1
#define HAVE_UNISTD_H 1
#define HAVE_INTTYPES_H 1
#define SIZEOF_INT 4
#define SIZEOF_LONG 8
#define SIZEOF_LONG_LONG 8
#define SIZEOF_VOIDP 8
#define PACKAGE "onig"
#define PACKAGE_VERSION "6.9.8"
#define VERSION "6.9.8"
H

cp "$CRATE_DIR/scripts/oniguruma-oracle.c" "$DEST/oniguruma-oracle.c"
S="$DEST/src/src"
# Oniguruma 6.9.8 predates GCC 14, which made some old C an error: keep
# those warnings.
"$CC" -O2 -w -std=gnu99 -Wno-error=incompatible-pointer-types \
  -Wno-error=int-conversion -Wno-error=implicit-function-declaration \
  -I"$S" -o "$DEST/oracle" "$DEST/oniguruma-oracle.c" \
  "$S/regerror.c" "$S/regparse.c" "$S/regext.c" "$S/regcomp.c" "$S/regexec.c" \
  "$S/regenc.c" "$S/regsyntax.c" "$S/regtrav.c" "$S/regversion.c" "$S/st.c" \
  "$S/onig_init.c" "$S/unicode.c" "$S/ascii.c" "$S/utf8.c" \
  "$S/unicode_unfold_key.c" "$S/unicode_fold1_key.c" "$S/unicode_fold2_key.c" \
  "$S/unicode_fold3_key.c"
echo "$COMMIT" > "$DEST/.pinned-commit"
echo "Oniguruma oracle built: $DEST/oracle"
