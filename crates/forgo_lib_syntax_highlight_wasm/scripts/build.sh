#!/bin/sh
# Builds the package into pkg/: the WebAssembly and its glue (wasm-bindgen,
# `--target web`), the wrapper (js/), and the minified grammars and
# language configurations of forgo_lib_languages, to load on demand.
#
# Needs the wasm32-unknown-unknown target and wasm-bindgen's CLI at the
# version Cargo.lock has (scripts/install-wasm-bindgen.sh installs it into
# target/tools). FEATURES adds cargo features (`languages`: every grammar
# compiled in).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/../.." && pwd)
out="$here/pkg"
bindgen="${WASM_BINDGEN:-$root/target/tools/bin/wasm-bindgen}"
[ -x "$bindgen" ] || bindgen=wasm-bindgen

cargo build --profile wasm -p forgo_lib_syntax_highlight_wasm \
    --target wasm32-unknown-unknown ${FEATURES:+--features "$FEATURES"}

rm -rf "$out"
mkdir -p "$out/grammars"
"$bindgen" --target web --out-dir "$out" --out-name highlight \
    "$root/target/wasm32-unknown-unknown/wasm/forgo_lib_syntax_highlight_wasm.wasm"
cp "$here/js/"*.js "$here/js/"*.d.ts "$here/js/package.json" "$out/"
cp "$root/crates/forgo_lib_languages/grammars/"*.json \
    "$root/crates/forgo_lib_languages/grammars/NOTICES.md" "$out/grammars/"
mkdir -p "$out/grammars/configurations"
cp "$root/crates/forgo_lib_languages/grammars/configurations/"*.json "$out/grammars/configurations/"
ls -l "$out/highlight_bg.wasm" | awk '{ print "pkg/highlight_bg.wasm:", $5, "bytes" }'
