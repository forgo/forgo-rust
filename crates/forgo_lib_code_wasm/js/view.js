// What a Document and an Engine both show of their text: its lines,
// highlighted, with its brackets, folding and outline.

import * as wasm from "./code.js";

const DEFAULT_THEME = "github-dark-default";

/** The roles' names, once asked for. */
let roles = null;

/** A text highlighted a line at a time, over the WebAssembly's `Document` or `Engine`. */
export class View {
  #doc;
  #theme = null;
  #themeColors = null;

  constructor(doc) {
    this.#doc = doc;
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
    return this.#doc.lineHtmlWith(i, format, theme, brackets);
  }

  /**
   * A built-in VS Code theme for `lineTokens`, by name (see `themes`), or
   * null for none: then a view colours by role.
   */
  get theme() {
    return this.#theme;
  }

  set theme(name) {
    this.#themeColors = null;
    this.#theme = null;
    if (!name) return;
    const [foreground, background] = wasm.colors(name);
    const flat = wasm.editorColors(name);
    const colors = { foreground, background };
    for (let k = 0; k + 1 < flat.length; k += 2) colors[flat[k]] = flat[k + 1];
    this.#themeColors = colors;
    this.#theme = name;
  }

  /**
   * The theme's colours for what's around the code, `{ foreground,
   * background, "editorCursor.foreground", … }` by VS Code's names, or null
   * without a theme.
   */
  get themeColors() {
    return this.#themeColors && { ...this.#themeColors };
  }

  #styled(i) {
    const colors = this.#themeColors;
    const brackets = Object.keys(colors).filter((k) => k.startsWith("bracket."));
    const flat = this.#doc.lineStyles(i, this.#theme);
    const out = [];
    for (let k = 0; k < flat.length; k += 2) {
      let s = flat[k];
      if (s === "bracket.unexpected") s = `color:${colors["editorBracketHighlight.unexpectedBracket.foreground"]}`;
      else if (s.startsWith("bracket.")) s = brackets.length ? `color:${colors[brackets[s.slice(8) % brackets.length]]}` : "";
      out.push(s ? { t: "text", v: flat[k + 1], s } : { t: "text", v: flat[k + 1] });
    }
    return out;
  }

  /**
   * Line `i` in pieces, `[{ t, v }]`: the `v`s make up the line, and each
   * `t` is its role (`keyword`, `string`, `fn`, `text`, …), for a palette
   * of the page's own. With a `theme`, each piece has its exact style
   * instead, as CSS declarations: `[{ t: "text", v, s }]` (no `s`: the
   * theme's `foreground`).
   */
  lineTokens(i) {
    if (this.#theme) return this.#styled(i);
    roles ??= wasm.roleNames();
    const flat = this.#doc.lineTokens(i);
    const text = this.#doc.line(i);
    const out = [];
    for (let k = 0, at = 0; k < flat.length; k += 2) {
      out.push({ t: roles[flat[k + 1]], v: text.slice(at, flat[k]) });
      at = flat[k];
    }
    return out;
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

  /** Lets go of the document's memory in the WebAssembly. */
  free() {
    this.#doc.free();
  }
}
