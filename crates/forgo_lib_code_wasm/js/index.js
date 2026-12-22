// forgo_lib_code in the browser: forgo_lib_syntax_highlight_wasm's
// highlighting (`highlighting.js`, built against this package's
// WebAssembly by scripts/build.sh), an Engine to edit with, and a Document.

export * from "./highlighting.js";
export { Document } from "./document.js";
export { Engine } from "./engine.js";
export { highlighter } from "./highlighter.js";
