#!/bin/sh
# Installs wasm-bindgen's CLI, at the version Cargo.lock has, into
# target/tools/bin (for scripts/build.sh).
set -eu
root=$(cd "$(dirname "$0")/../../.." && pwd)
version=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3; exit }' "$root/Cargo.lock")
cargo install wasm-bindgen-cli --version "$version" --locked --root "$root/target/tools"
