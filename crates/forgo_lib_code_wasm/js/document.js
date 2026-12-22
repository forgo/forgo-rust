// forgo_lib_code's Document in the browser: a text kept highlighted as it's
// edited, with VS Code's editing rules, brackets, folding and an outline.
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

  /**
   * Types `text` with the selection from `anchor` to `head`, as VS Code
   * types in the language: pairs closed (`(` gives `()`), closings typed
   * over (those at `closed`, put in by the editor), selections wrapped. The
   * edit is made: `{ from, to, text, removed, anchor, head, closed }`.
   */
  typing(anchor, head, text, closed = []) {
    return keystroke(
      this.#doc.typing(anchor.line, anchor.column, head.line, head.column, text, flat(closed)),
    );
  }

  /** Enter, by the language's on-enter rules and brackets (`indent`: one level). The edit is made. */
  enter(anchor, head, indent = "    ") {
    return keystroke(this.#doc.enter(anchor.line, anchor.column, head.line, head.column, indent));
  }

  /** Backspace: a pair the editor closed deleted whole; indentation back to the last stop. The edit is made. */
  backspace(anchor, head, closed = [], indent = 4) {
    return keystroke(
      this.#doc.backspace(anchor.line, anchor.column, head.line, head.column, flat(closed), indent),
    );
  }

  /** The selected lines commented, or uncommented (null if the language has no line comment). The edit is made. */
  toggleLineComment(anchor, head) {
    return keystroke(this.#doc.toggleLineComment(anchor.line, anchor.column, head.line, head.column));
  }
}

function flat(places) {
  return places.flatMap((p) => [p.line, p.column]);
}

/** A keystroke's result from the WebAssembly, as an object. */
function keystroke(k) {
  if (!k) return null;
  const p = k.places();
  const out = {
    from: { line: p[0], column: p[1] },
    to: { line: p[2], column: p[3] },
    text: k.text,
    removed: k.removed,
    anchor: { line: p[4], column: p[5] },
    head: { line: p[6], column: p[7] },
    closed: p[8] < 0 ? null : { line: p[8], column: p[9] },
  };
  k.free();
  return out;
}
