// forgo_lib_code's Document in the browser: a text kept highlighted as it's
// edited, with VS Code's editing rules, brackets, folding and an outline.
// Load the WebAssembly first (`load`, from index.js).

import * as wasm from "./code.js";

const DEFAULT_THEME = "github-dark-default";

/**
 * A text being edited, kept highlighted as it changes: for an editor in
 * the page. Places are `{ line, column }`, from 0, columns in UTF-16 code
 * units (as JavaScript strings count). An edit highlights its lines again,
 * and the lines after it only as far as their highlighting changes; lines
 * are highlighted when asked for (`lineHtml`), or a few at a time between
 * frames (`highlight`), and `changed()` says which to paint again. Call
 * `free()` when done with it.
 */
export class Document {
  #doc;

  constructor(code, language) {
    this.#doc = new wasm.Document(code, language);
  }

  /** How many lines it has (an empty text has one). */
  get lineCount() {
    return this.#doc.lineCount;
  }

  /** Line `i`, without its line break. */
  line(i) {
    return this.#doc.line(i);
  }

  /** The whole text. */
  get text() {
    return this.#doc.text();
  }

  /** Replaces the text from `from` to `to` with `text`. */
  edit(from, to, text) {
    this.#doc.edit(from.line, from.column, to.line, to.column, text);
  }

  /** Highlights up to `lines` more lines (all by default): whether all are. */
  highlight(lines = Infinity) {
    return this.#doc.highlight(Math.min(lines, 0xffffffff));
  }

  /** The lines whose highlighting changed since last asked, `{ start, end }` (end not included), or null. */
  changed() {
    const r = this.#doc.takeChanged();
    return r.length === 2 ? { start: r[0], end: r[1] } : null;
  }

  /**
   * Line `i` as HTML, without its line break: scope classes by default (with
   * `stylesheet`), or `format: "inline"` styles from `theme`, or "short".
   */
  lineHtml(i, { format = "classes", theme = DEFAULT_THEME, brackets = false } = {}) {
    return brackets ? this.#doc.lineHtmlWith(i, format, theme, true) : this.#doc.lineHtml(i, format, theme);
  }

  /**
   * The document's outline: each function, class, type and heading its
   * grammar marks as defined, `{ name, kind, line, column, end, depth }`
   * (`end` the last line it spans), in order.
   */
  symbols(tabSize = 4) {
    const o = this.#doc.symbols(tabSize);
    const { names, kinds, places } = o;
    o.free();
    return names.map((name, i) => ({
      name,
      kind: kinds[i],
      line: places[4 * i],
      column: places[4 * i + 1],
      end: places[4 * i + 2],
      depth: places[4 * i + 3],
    }));
  }

  /** The ranges of lines that fold, as VS Code finds them: `[{ start, end }]` (the start line stays shown), outermost first. */
  foldingRanges(tabSize = 4) {
    const v = this.#doc.foldingRanges(tabSize);
    const out = [];
    for (let i = 0; i + 1 < v.length; i += 2) out.push({ start: v[i], end: v[i + 1] });
    return out;
  }

  /** The bracket touching `place` and its pair: `[{ line, column, length }, …]`, or null. */
  matchingBracket(place) {
    const v = this.#doc.matchingBracket(place.line, place.column);
    if (v.length !== 6) return null;
    return [
      { line: v[0], column: v[1], length: v[2] },
      { line: v[3], column: v[4], length: v[5] },
    ];
  }

  /** Line `i` as ranges for the CSS Custom Highlight API, from the line's start. */
  lineRanges(i, theme = DEFAULT_THEME) {
    const r = this.#doc.lineRanges(i, theme);
    const out = { offsets: r.offsets, names: r.names, css: r.css };
    r.free();
    return out;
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

  /** Lets go of the document's memory in the WebAssembly. */
  free() {
    this.#doc.free();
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
