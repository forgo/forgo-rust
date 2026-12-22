// forgo_lib_code's Document in the browser: a text kept highlighted as it's
// edited, with brackets, folding and an outline: the text without an Engine's
// cursors and commands.
// Load the WebAssembly first (`load`, from index.js).

import * as wasm from "./code.js";
import { View } from "./view.js";

/**
 * A text being edited, kept highlighted as it changes: for an editor in
 * the page. Places are `{ line, column }`, from 0, columns in UTF-16 code
 * units (as JavaScript strings count). An edit highlights its lines again,
 * and the lines after it only as far as their highlighting changes; lines
 * are highlighted when asked for (`lineHtml`), or a few at a time between
 * frames (`highlight`), and `changed()` says which to paint again. Call
 * `free()` when done with it.
 */
export class Document extends View {
  #doc;

  constructor(code, language) {
    const doc = new wasm.Document(code, language);
    super(doc);
    this.#doc = doc;
  }

  /** Replaces the text from `from` to `to` with `text`. */
  edit(from, to, text) {
    this.#doc.edit(from.line, from.column, to.line, to.column, text);
  }
}
