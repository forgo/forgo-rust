#!/bin/sh
# Builds the package into pkg/: the WebAssembly (forgo_lib_code's document
# and forgo_lib_syntax_highlight_wasm's highlighting, in one module) and its
# glue (wasm-bindgen, `--target web`), forgo_lib_syntax_highlight_wasm's
# wrapper (as highlighting.js, over this module), this package's wrapper
# (js/: the document and the editor), and forgo_lib_languages' grammars and
# language configurations, to load on demand.
#
# Needs the wasm32-unknown-unknown target and wasm-bindgen's CLI at the
# version Cargo.lock has (forgo_lib_syntax_highlight_wasm's
# scripts/install-wasm-bindgen.sh installs it into target/tools). FEATURES
# adds cargo features (`languages`: every grammar compiled in).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/../.." && pwd)
highlight="$root/crates/forgo_lib_syntax_highlight_wasm"
out="$here/pkg"
bindgen="${WASM_BINDGEN:-$root/target/tools/bin/wasm-bindgen}"
[ -x "$bindgen" ] || bindgen=wasm-bindgen

cargo build --manifest-path "$root/Cargo.toml" --profile wasm -p forgo_lib_code_wasm \
    --target wasm32-unknown-unknown ${FEATURES:+--features "$FEATURES"}

rm -rf "$out"
mkdir -p "$out/grammars/configurations"
"$bindgen" --target web --out-dir "$out" --out-name code \
    "$root/target/wasm32-unknown-unknown/wasm/forgo_lib_code_wasm.wasm"
# The highlighting's wrapper, over this package's module.
sed 's#from "./highlight.js";#from "./code.js";#' "$highlight/js/index.js" > "$out/highlighting.js"
grep -q 'from "./code.js";' "$out/highlighting.js"
cp "$highlight/js/index.d.ts" "$out/highlighting.d.ts"
cp "$here/js/"*.js "$here/js/"*.d.ts "$here/js/package.json" "$out/"
cp "$root/crates/forgo_lib_languages/grammars/"*.json \
    "$root/crates/forgo_lib_languages/grammars/NOTICES.md" "$out/grammars/"
cp "$root/crates/forgo_lib_languages/grammars/configurations/"*.json "$out/grammars/configurations/"
ls -l "$out/code_bg.wasm" | awk '{ print "pkg/code_bg.wasm:", $5, "bytes" }'
