// An editor surface over forgo_lib_code's Engine: only the lines on screen
// are in the page, highlighted as VS Code highlights them as the text is
// edited; every cursor and selection, moved by VS Code's keys and mouse;
// typing, IME, cut, copy, paste, undo and redo. The Engine keeps the text,
// the cursors and what can be undone; this draws them, and tells it what
// the keys, the mouse and the clipboard ask for. A hidden textarea that
// follows the caret takes the focus, the keys and the input.
//
// Positions are { line, column }, from 0, columns in UTF-16 code units (as
// JavaScript strings count).

import { Engine, stylesheet, colors, editorColors } from "./index.js";
import { keymap, system } from "./keys.js";

/** Lines rendered beyond the screen, above and below. */
const OVERSCAN = 8;
/** Milliseconds of highlighting per idle slice. */
const SLICE = 6;

const BASE_CSS = `
.hl-editor { position: relative; overflow: hidden; outline: none;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace;
  font-size: 13px; line-height: 1.5; cursor: text; }
.hl-editor-scroller { position: absolute; inset: 0; overflow: auto; background-color: inherit; }
.hl-editor-sizer { position: relative; display: flex; min-width: 100%; background-color: inherit; }
.hl-editor-gutter { position: sticky; left: 0; z-index: 2; flex: none; background-color: inherit;
  user-select: none; cursor: default; }
.hl-editor-gutter > div { position: absolute; left: 0; right: 0; }
.hl-editor-number { height: var(--hl-line-height); padding: 0 12px 0 8px; text-align: right;
  white-space: pre; color: var(--hl-line-number, color-mix(in srgb, currentColor 45%, transparent)); }
.hl-editor-number.hl-current { color: var(--hl-line-number-active, currentColor); }
.hl-editor-number { position: relative; }
.hl-editor-fold { position: absolute; right: 0; width: 12px; text-align: center; cursor: pointer;
  opacity: 0; transition: opacity 0.1s; }
.hl-editor-gutter:hover .hl-editor-fold, .hl-editor-fold.hl-folded { opacity: 0.8; }
.hl-editor-sticky { position: absolute; top: 0; left: 0; z-index: 3; overflow: hidden;
  background-color: inherit; box-shadow: 0 3px 4px -3px color-mix(in srgb, currentColor 45%, transparent); }
.hl-editor-sticky:empty { display: none; }
.hl-editor-sticky > div { display: flex; cursor: pointer; background-color: inherit; }
.hl-editor-sticky > div:hover { background-color: color-mix(in srgb, currentColor 8%, transparent); }
.hl-editor-sticky .hl-editor-number { flex: none; }
.hl-editor-sticky .hl-editor-line { flex: none; }
.hl-editor-folded-marker { margin-left: 6px; padding: 0 4px; border-radius: 3px; cursor: pointer;
  background-color: color-mix(in srgb, currentColor 14%, transparent); }
.hl-editor-content { position: relative; flex: auto; }
.hl-editor-lines { position: absolute; left: 0; top: 0; min-width: 100%; }
.hl-editor-line { height: var(--hl-line-height); padding: 0 16px 0 4px; white-space: pre; }
.hl-editor-selection, .hl-editor-carets { pointer-events: none; }
.hl-editor-carets { position: absolute; left: 0; top: 0; z-index: 1; }
.hl-editor-selection { position: absolute; inset: 0; }
.hl-editor-selection > div { position: absolute;
  background-color: var(--hl-selection, color-mix(in srgb, currentColor 22%, transparent)); }
.hl-editor-selection > .hl-current-line { left: 0; right: 0; background-color: var(--hl-current-line, transparent); }
.hl-editor-selection > .hl-bracket-match { box-sizing: border-box; background-color: var(--hl-match-background, transparent);
  border: 1px solid var(--hl-match-border, color-mix(in srgb, currentColor 50%, transparent)); }
.hl-editor-caret { position: absolute; width: 2px; background-color: var(--hl-caret, currentColor);
  animation: hl-editor-blink 1.1s steps(1) infinite; }
.hl-editor:not(:focus-within) .hl-editor-caret { visibility: hidden; }
@keyframes hl-editor-blink { 50% { opacity: 0; } }
@media (prefers-reduced-motion: reduce) { .hl-editor-caret { animation: none; } }
.hl-editor-input { position: absolute; width: 1px; height: 1px; padding: 0; border: 0; margin: 0;
  opacity: 0; resize: none; overflow: hidden; white-space: pre; z-index: -1; }
.hl-editor-input.hl-composing { opacity: 1; z-index: 3; width: auto; min-width: 2em;
  height: var(--hl-line-height); font: inherit; line-height: inherit; color: inherit;
  background-color: inherit; outline: 1px solid color-mix(in srgb, currentColor 40%, transparent); }
`;

const inserted = new Set();

function insertCss(key, css) {
  if (inserted.has(key)) return;
  inserted.add(key);
  const style = document.createElement("style");
  style.textContent = css;
  document.head.appendChild(style);
}

/** The type VS Code puts what its `paste` takes on the clipboard as, beside the text. */
const CLIPBOARD = "vscode-editor-data";

/** Commands that leave the view where it is (as VS Code's do). */
const STILL = new Set([
  "editor.action.selectAll",
  "editor.action.selectHighlights",
  "editor.action.insertCursorAtEndOfEachLineSelected",
]);

function compare(a, b) {
  return a.line - b.line || a.column - b.column;
}

function element(tag, className, parent) {
  const e = document.createElement(tag);
  if (className) e.className = className;
  if (parent) parent.appendChild(e);
  return e;
}

/** The editor's colours with a theme: CSS variables, and a colour for each bracket level (VS Code's 30). */
function editorCss(themeClass, c) {
  const vars = {
    "--hl-caret": c["editorCursor.foreground"],
    "--hl-selection": c["editor.selectionBackground"],
    "--hl-current-line": c["editor.lineHighlightBackground"],
    "--hl-line-number": c["editorLineNumber.foreground"],
    "--hl-line-number-active": c["editorLineNumber.activeForeground"],
    "--hl-match-background": c["editorBracketMatch.background"],
    "--hl-match-border": c["editorBracketMatch.border"],
  };
  let css = `.${themeClass}.hl-editor{${Object.entries(vars)
    .filter(([, v]) => v)
    .map(([k, v]) => `${k}:${v}`)
    .join(";")}}\n`;
  const brackets = Object.keys(c).filter((k) => k.startsWith("bracket.")).map((k) => c[k]);
  if (brackets.length > 0) {
    for (let level = 0; level < 30; level++) {
      css += `.${themeClass} [class="hl-editor.bracket.${level}"]{color:${brackets[level % brackets.length]}}\n`;
    }
  }
  const unexpected = c["editorBracketHighlight.unexpectedBracket.foreground"];
  if (unexpected) css += `.${themeClass} [class="hl-editor.bracket.unexpected"]{color:${unexpected}}\n`;
  return css;
}

const normal = (text) => text.replace(/\r\n?/g, "\n");

const isCaret = (s) => compare(s.anchor, s.head) === 0;

/** A selection's ends, in order. */
const ends = (s) => (compare(s.anchor, s.head) <= 0 ? [s.anchor, s.head] : [s.head, s.anchor]);

/**
 * An editor over a text: `new Editor(parent, { text, language, theme })`.
 * The parent sets its size (it fills it).
 */
export class Editor {
  #engine;
  #theme;
  #root;
  #scroller;
  #sizer;
  #gutter;
  #numbers;
  #content;
  #selection;
  #lines;
  #carets;
  #input;
  #lineHeight = 0;
  /** Lines rendered: [first, last). */
  #first = 0;
  #last = 0;
  /** Each rendered line's element, by line. */
  #elements = new Map();
  /** Each line's HTML, as last highlighted. */
  #html = new Map();
  #width = 0;
  /** Every selection, the primary first, as the engine last had them. */
  #selections = [];
  #idle = false;
  #frame = 0;
  #resize;
  #options;
  #keymap = keymap();
  /** Tab moves the focus on, instead of indenting (VS Code's Toggle Tab Key Moves Focus). */
  #tabMoves = false;
  /** A character's width, in pixels. */
  #charWidth = 0;
  #composing = false;
  #language;
  /** Lines pinned at the top (sticky scroll), and whether it's on. */
  #sticky;
  #stickyOn;
  /** The first lines of the ranges folded. */
  #folded = new Set();
  /** The ranges that fold (`{ start, end }`), or null to find again. */
  #ranges = null;
  /** The outline (`Engine.symbols`), or null to find again. */
  #symbols = null;
  /** The lines shown, in order, when some are folded (else every line). */
  #rows = null;
  /** Each line's row (-1: folded away), when some are folded. */
  #rowOf = null;

  constructor(
    parent,
    {
      text = "",
      language = "plaintext",
      theme = "github-dark-default",
      readOnly = false,
      indent = "    ",
      stickyScroll = true,
      options = {},
    } = {},
  ) {
    this.#stickyOn = stickyScroll;
    const size = indent.startsWith("\t") ? 4 : indent.length;
    this.#options = { tabSize: size, indentSize: size, insertSpaces: !indent.startsWith("\t"), readOnly, ...options };
    this.#engine = new Engine(normal(text), language, this.#options);
    this.#selections = this.#engine.selections;
    this.#language = language;
    insertCss("base", BASE_CSS);

    const root = element("div", "hl-editor", parent);
    this.#root = root;
    this.theme = theme;
    root.style.width = "100%";
    root.style.height = "100%";
    this.#scroller = element("div", "hl-editor-scroller", root);
    this.#sticky = element("div", "hl-editor-sticky", root);
    this.#sizer = element("div", "hl-editor-sizer", this.#scroller);
    this.#gutter = element("div", "hl-editor-gutter", this.#sizer);
    this.#numbers = element("div", "", this.#gutter);
    this.#content = element("div", "hl-editor-content", this.#sizer);
    this.#selection = element("div", "hl-editor-selection", this.#content);
    this.#lines = element("div", "hl-editor-lines", this.#content);
    this.#carets = element("div", "hl-editor-carets", this.#content);
    const input = element("textarea", "hl-editor-input", this.#content);
    input.readOnly = this.#options.readOnly;
    input.spellcheck = false;
    input.setAttribute("autocomplete", "off");
    input.setAttribute("autocapitalize", "off");
    input.setAttribute("aria-label", "Code");
    input.setAttribute("aria-multiline", "true");
    this.#input = input;

    // The line height, from a line as the stylesheet sets it.
    const probe = element("div", "hl-editor-line", this.#lines);
    const letters = element("span", "", probe);
    letters.textContent = "x".repeat(32);
    this.#lineHeight = probe.getBoundingClientRect().height || 20;
    this.#charWidth = letters.getBoundingClientRect().width / 32 || 8;
    probe.remove();
    root.style.tabSize = String(this.#options.tabSize);
    root.style.setProperty("--hl-line-height", `${this.#lineHeight}px`);

    this.#scroller.addEventListener("scroll", () => {
      this.#stickyScrolled();
      this.#schedule();
    });
    // Focused, the textarea's text (the selection) is selected, for copy.
    input.addEventListener("focus", () => input.select());
    input.addEventListener("keydown", (e) => this.#key(e));
    input.addEventListener("beforeinput", (e) => this.#beforeInput(e));
    input.addEventListener("copy", (e) => this.#clipboard(e, false));
    input.addEventListener("cut", (e) => this.#clipboard(e, true));
    input.addEventListener("paste", (e) => this.#paste(e));
    input.addEventListener("compositionstart", () => this.#compose(true));
    input.addEventListener("compositionend", (e) => this.#compose(false, e.data));
    this.#content.addEventListener("mousedown", (e) => this.#mouseDown(e, false));
    this.#numbers.addEventListener("mousedown", (e) => {
      if (!e.target.closest(".hl-editor-fold")) this.#mouseDown(e, true);
    });
    root.addEventListener("mousedown", (e) => {
      if (e.target !== input) e.preventDefault();
      input.focus({ preventScroll: true });
    });
    if (typeof ResizeObserver !== "undefined") {
      this.#resize = new ResizeObserver(() => this.#schedule());
      this.#resize.observe(root);
    }
    this.#render();
    this.#highlightIdle();
  }

  /** The Engine under it: its lines, highlighting and brackets. Edits and selections go through the editor. */
  get engine() {
    return this.#engine;
  }

  /** The theme: a built-in theme's name. */
  get theme() {
    return this.#theme;
  }

  /** Colours the editor with another built-in theme (its lines' classes stay as they are). */
  set theme(name) {
    const root = this.#root;
    if (this.#theme) root.classList.remove(`hl-theme-${this.#theme}`);
    const themeClass = `hl-theme-${name}`;
    insertCss(themeClass, stylesheet(name, { selector: `.${themeClass}` }) + editorCss(themeClass, editorColors(name)));
    const [color, background] = colors(name);
    root.classList.add(themeClass);
    root.style.color = color;
    root.style.backgroundColor = background;
    this.#theme = name;
  }

  /** The language the text is highlighted as. */
  get language() {
    return this.#language;
  }

  /** Highlights the text as another language (its grammar added already). The text, selection and history stay. */
  set language(name) {
    this.#engine.setLanguage(name);
    this.#language = name;
    this.#html.clear();
    this.#elements.clear();
    this.#ranges = null;
    this.#symbols = null;
    if (this.#folded.size) this.#foldsChanged();
    else this.#render();
    this.#highlightIdle();
  }

  /** The whole text. */
  get text() {
    return this.#engine.text;
  }

  /** The editor's element. */
  get element() {
    return this.#root;
  }

  /** The line height, in pixels. */
  get lineHeight() {
    return this.#lineHeight;
  }

  /** The lines in the page now: `{ first, last }` (last not included). */
  get rendered() {
    return { first: this.#first, last: this.#last };
  }

  /** The primary selection: where it started (anchor) and where its caret is (head). */
  get selection() {
    const { anchor, head } = this.#selections[0];
    return { anchor: { ...anchor }, head: { ...head } };
  }

  /** Every selection, the primary first. */
  get selections() {
    return this.#selections.map(({ anchor, head }) => ({ anchor: { ...anchor }, head: { ...head } }));
  }

  /** Sets them (those that touch become one), and scrolls the primary's caret into view. */
  set selections(all) {
    this.#engine.selections = all;
    this.#sync();
  }

  /** The selected text: each selection's, in the text's order, a line break between. */
  get selectedText() {
    return this.#selections.every(isCaret) ? "" : this.#engine.copy().text;
  }

  /** The settings, by VS Code's names (`tabSize`, `autoClosingBrackets`, …). */
  get options() {
    return { ...this.#options };
  }

  /** Sets the settings given; the others stay. */
  setOptions(options) {
    this.#engine.setOptions(options);
    this.#options = { ...this.#options, ...options };
    this.#input.readOnly = this.#options.readOnly;
    this.#root.style.tabSize = String(this.#options.tabSize);
    if (options.tabSize) {
      this.#ranges = null;
      this.#symbols = null;
    }
    this.#render();
  }

  /** Whether it can't be edited (`setText` still works). */
  get readOnly() {
    return this.#options.readOnly;
  }

  set readOnly(value) {
    this.setOptions({ readOnly: Boolean(value) });
  }

  /**
   * Runs a command by VS Code's ID, with its arguments: the engine's (see
   * `Engine.command`) and the editor's own (folding and scrolling).
   * Whether the text changed.
   */
  command(id, args) {
    const lh = this.#lineHeight;
    const page = Math.max(1, Math.floor(this.#scroller.clientHeight / lh) - 2);
    const scroll = (rows) => (this.#scroller.scrollTop += rows * lh);
    const own = {
      "editor.fold": () => this.fold(),
      "editor.unfold": () => this.unfold(),
      "editor.toggleFold": () => this.unfold() || this.fold(),
      "editor.foldAll": () => this.foldAll(),
      "editor.unfoldAll": () => this.unfoldAll(),
      scrollLineUp: () => scroll(-1),
      scrollLineDown: () => scroll(1),
      scrollPageUp: () => scroll(-page),
      scrollPageDown: () => scroll(page),
      "editor.action.toggleTabFocusMode": () => (this.#tabMoves = !this.#tabMoves),
    };
    if (Object.hasOwn(own, id)) {
      own[id]();
      return false;
    }
    const paged = /Page(Up|Down)(Select)?$/.exec(id);
    if (paged) {
      this.#engine.setOptions({ pageSize: page });
      scroll(paged[1] === "Up" ? -page : page);
    }
    const changed = this.#engine.command(id, args);
    this.#sync(!STILL.has(id));
    return changed;
  }

  /** Replaces every selection with `text` (as pasting it does). */
  replaceSelection(text) {
    this.command("paste", { text: normal(text) });
  }

  /** Replaces the whole text (a step to undo). */
  setText(text) {
    const line = this.#engine.lineCount - 1;
    this.#engine.replace({ line: 0, column: 0 }, { line, column: this.#engine.line(line).length }, normal(text));
    this.#sync();
  }

  /** Undoes the last step; whether there was one. */
  undo() {
    return this.command("undo");
  }

  /** Does again the last step undone; whether there was one. */
  redo() {
    return this.command("redo");
  }

  /** Selects from `anchor` to `head` (a caret, if only `anchor`), and scrolls the caret into view. */
  setSelection(anchor, head = anchor) {
    this.selections = [{ anchor, head }];
  }

  /** Focuses the editor. */
  focus() {
    this.#input.focus({ preventScroll: true });
  }

  /** Scrolls so that `line` is the first on screen. */
  scrollToLine(line) {
    this.#scroller.scrollTop = Math.max(0, this.#row(line)) * this.#lineHeight;
    this.#render();
  }

  /** Removes the editor and lets go of its document. */
  destroy() {
    cancelAnimationFrame(this.#frame);
    this.#resize?.disconnect();
    this.#root.remove();
    this.#engine.free();
  }

  /** The ranges of lines that fold: `{ start, end }`, the start shown. */
  get foldingRanges() {
    return this.#foldingRanges();
  }

  /** The document's outline: its functions, classes, types and headings (see `Engine.symbols`). */
  get symbols() {
    this.#symbols ??= this.#engine.symbols(this.#options.tabSize);
    return this.#symbols;
  }

  /** The first lines of the ranges folded. */
  get folded() {
    return [...this.#folded].sort((a, b) => a - b);
  }

  /** Folds the range starting at `line` (or the innermost containing it). */
  fold(line = this.#selections[0].head.line) {
    const range =
      this.#foldingRanges().find((r) => r.start === line) ??
      this.#foldingRanges()
        .filter((r) => r.start < line && line <= r.end && !this.#folded.has(r.start))
        .at(-1);
    if (!range) return false;
    this.#folded.add(range.start);
    this.#foldsChanged();
    this.#selectShown();
    return true;
  }

  /** Unfolds the range starting at `line` (or every one folded around it). */
  unfold(line = this.#selections[0].head.line) {
    let changed = this.#folded.delete(line);
    for (const r of this.#foldingRanges()) {
      if (r.start < line && line <= r.end && this.#folded.delete(r.start)) changed = true;
    }
    if (changed) this.#foldsChanged();
    return changed;
  }

  /** Folds every range. */
  foldAll() {
    for (const r of this.#foldingRanges()) this.#folded.add(r.start);
    this.#foldsChanged();
    this.#selectShown();
  }

  /** Unfolds every range. */
  unfoldAll() {
    this.#folded.clear();
    this.#foldsChanged();
  }

  /** Carets out of the lines folded away: to the end of the line they're folded into. */
  #selectShown() {
    const rowOf = this.#rowOf;
    if (!rowOf || this.#selections.every((s) => rowOf[s.head.line] >= 0)) return;
    this.#engine.selections = this.#selections.map((s) => {
      if (rowOf[s.head.line] >= 0) return s;
      let line = s.head.line;
      while (rowOf[line] < 0) line--;
      const p = { line, column: this.#engine.line(line).length };
      return { anchor: p, head: p };
    });
    this.#sync(false);
  }

  #foldingRanges() {
    this.#ranges ??= this.#engine.foldingRanges(this.#options.tabSize);
    return this.#ranges;
  }

  /** The rows again after folding or unfolding, and the lines rendered again. */
  #foldsChanged() {
    const n = this.#engine.lineCount;
    const hidden = [];
    if (this.#folded.size === 0) {
      this.#rows = null;
      this.#rowOf = null;
    } else {
      const ends = new Map(this.#foldingRanges().map((r) => [r.start, r.end]));
      for (const start of [...this.#folded]) if (!ends.has(start)) this.#folded.delete(start);
      const rows = [];
      const rowOf = new Int32Array(n).fill(-1);
      let hiddenTo = -1;
      for (let i = 0; i < n; i++) {
        if (i <= hiddenTo) continue;
        rowOf[i] = rows.length;
        rows.push(i);
        if (this.#folded.has(i)) {
          hiddenTo = ends.get(i);
          hidden.push({ start: i + 1, end: hiddenTo });
        }
      }
      this.#rows = this.#folded.size ? rows : null;
      this.#rowOf = this.#folded.size ? rowOf : null;
    }
    this.#engine.setHiddenLines(hidden);
    this.#elements.clear();
    this.#render();
  }

  /** A line's row on screen (-1 if folded away). */
  #row(line) {
    return this.#rowOf ? this.#rowOf[line] : line;
  }

  /** The line on a row. */
  #lineAt(row) {
    if (!this.#rows) return Math.max(0, Math.min(this.#engine.lineCount - 1, row));
    return this.#rows[Math.max(0, Math.min(this.#rows.length - 1, row))];
  }

  #rowCount() {
    return this.#rows ? this.#rows.length : this.#engine.lineCount;
  }

  /** A line's top, in pixels (null if folded away). */
  #top(line) {
    const row = this.#row(line);
    return row < 0 ? null : row * this.#lineHeight;
  }

  // Rendering -------------------------------------------------------------

  #schedule() {
    if (this.#frame) return;
    this.#frame = requestAnimationFrame(() => {
      this.#frame = 0;
      this.#render();
    });
  }

  #render() {
    const lh = this.#lineHeight;
    const n = this.#engine.lineCount;
    const top = this.#scroller.scrollTop;
    const height = this.#scroller.clientHeight || lh * 30;
    const rowCount = this.#rowCount();
    const firstRow = Math.max(0, Math.floor(top / lh) - OVERSCAN);
    const lastRow = Math.min(rowCount, Math.ceil((top + height) / lh) + OVERSCAN);
    const first = this.#lineAt(firstRow);
    const last = lastRow >= rowCount ? n : this.#lineAt(lastRow);
    this.#sizer.style.height = `${rowCount * lh}px`;
    this.#gutter.style.width = `${String(n).length + 3}ch`;
    // The lines on screen highlighted as their text now is (an edit may
    // change lines after it), and those whose highlighting changed since
    // their HTML was written forgotten.
    if (last > first) this.#engine.lineHtml(last - 1, { format: "classes", theme: this.#theme });
    this.#takeChanged(true);
    const elements = new Map();
    const lines = [];
    const numbers = [];
    const starts = this.#ranges ? new Set(this.#ranges.map((r) => r.start)) : null;
    for (let row = firstRow; row < lastRow; row++) {
      const i = this.#lineAt(row);
      let e = this.#elements.get(i);
      if (!e || !this.#html.has(i)) {
        e = document.createElement("div");
        e.className = "hl-editor-line";
        e.innerHTML = this.#lineHtml(i);
        if (this.#folded.has(i)) {
          const marker = element("span", "hl-editor-folded-marker", e);
          marker.textContent = "⋯";
          marker.addEventListener("mousedown", (m) => {
            m.stopPropagation();
            m.preventDefault();
            this.unfold(i);
          });
        }
      }
      elements.set(i, e);
      lines.push(e);
      const number = document.createElement("div");
      number.className = i === this.#selections[0].head.line ? "hl-editor-number hl-current" : "hl-editor-number";
      number.dataset.line = String(i);
      number.textContent = String(i + 1);
      if (starts?.has(i)) {
        const folded = this.#folded.has(i);
        const chevron = element("span", folded ? "hl-editor-fold hl-folded" : "hl-editor-fold", number);
        chevron.textContent = folded ? "›" : "⌄";
        chevron.title = folded ? "Unfold" : "Fold";
        chevron.addEventListener("mousedown", (m) => {
          m.preventDefault();
          if (this.#folded.has(i)) this.unfold(i);
          else this.fold(i);
        });
      }
      numbers.push(number);
    }
    this.#elements = elements;
    this.#first = first;
    this.#last = last;
    this.#lines.replaceChildren(...lines);
    this.#lines.style.top = `${firstRow * lh}px`;
    this.#numbers.replaceChildren(...numbers);
    this.#numbers.style.top = `${firstRow * lh}px`;
    // Folding ranges found when there's time (as VS Code does), for the gutter.
    if (!this.#ranges || (!this.#symbols && this.#engine.highlight(0))) this.#findRangesIdle();
    this.#renderSticky();
    // As wide as the widest line seen.
    for (const e of lines) this.#width = Math.max(this.#width, e.scrollWidth);
    this.#content.style.minWidth = `${this.#width}px`;
    // Highlighting done while rendering is current: nothing to redo.
    this.#takeChanged(false);
    this.#drawSelection();
  }

  #lineHtml(i) {
    let html = this.#html.get(i);
    if (html === undefined) {
      html = this.#engine.lineHtml(i, { format: "classes", theme: this.#theme, brackets: true });
      this.#html.set(i, html);
    }
    return html;
  }

  /** Forgets the HTML of lines whose highlighting changed (if `forget`). */
  #takeChanged(forget) {
    const changed = this.#engine.changed();
    if (!changed || !forget) return changed;
    for (let i = changed.start; i < changed.end; i++) this.#html.delete(i);
    return changed;
  }

  /** Highlights the rest of the text in slices of idle time. */
  #highlightIdle() {
    if (this.#idle) return;
    this.#idle = true;
    const later = globalThis.requestIdleCallback ?? ((f) => setTimeout(f, 1));
    later(() => {
      this.#idle = false;
      if (!this.#root.isConnected) return;
      const start = performance.now();
      let done = false;
      while (!done && performance.now() - start < SLICE) done = this.#engine.highlight(64);
      const changed = this.#takeChanged(true);
      if (changed && changed.start < this.#last && changed.end > this.#first) this.#schedule();
      if (!done) this.#highlightIdle();
      else if (!this.#symbols) this.#findRangesIdle();
    });
  }

  /** The lines that stay at the top: the first lines of the ranges around the top line. */
  get stickyLines() {
    return [...this.#sticky.children].map((e) => Number(e.dataset.line));
  }

  /**
   * Sticky scroll, as VS Code's (from folding ranges): the first lines of
   * the ranges around the line at the top, outermost first, up to five,
   * each while its range goes on below the lines pinned above it.
   */
  #renderSticky() {
    if (!this.#stickyOn || !this.#ranges) {
      this.#sticky.replaceChildren();
      return;
    }
    const lh = this.#lineHeight;
    const topRow = Math.floor(this.#scroller.scrollTop / lh);
    const lines = [];
    // The outline's symbols when there are any (VS Code's outline model:
    // a function's own line, even when its signature runs on), else the
    // folding ranges.
    const symbols = this.#symbols?.filter((s) => s.end > s.line).map((s) => ({ start: s.line, end: s.end }));
    let ranges = symbols?.length ? symbols : this.#ranges;
    while (lines.length < 5) {
      // The line just under those pinned so far.
      const row = topRow + lines.length;
      if (row >= this.#rowCount()) break;
      const line = this.#lineAt(row);
      const r = ranges.find(
        (r) => r.start < line && line < r.end && this.#row(r.start) >= 0 && this.#row(r.start) < row,
      );
      if (!r) break;
      lines.push(r.start);
      ranges = ranges.filter((q) => q.start > r.start && q.end <= r.end);
    }
    const shown = this.#sticky.children;
    if (lines.length === shown.length && lines.every((l, i) => Number(shown[i].dataset.line) === l)) {
      this.#stickyScrolled();
      return;
    }
    const gutter = this.#gutter.offsetWidth;
    const rows = lines.map((line) => {
      const row = document.createElement("div");
      row.dataset.line = String(line);
      const number = element("div", "hl-editor-number", row);
      number.style.width = `${gutter}px`;
      number.style.boxSizing = "border-box";
      number.textContent = String(line + 1);
      const text = element("div", "hl-editor-line", row);
      text.innerHTML = this.#lineHtml(line);
      row.addEventListener("mousedown", (e) => {
        e.preventDefault();
        e.stopPropagation();
        this.#input.focus({ preventScroll: true });
        this.setSelection({ line, column: this.#engine.line(line).length });
        this.#scroller.scrollTop = this.#row(line) * lh;
        this.#render();
      });
      return row;
    });
    this.#sticky.replaceChildren(...rows);
    this.#sticky.style.right = `${this.#scroller.offsetWidth - this.#scroller.clientWidth}px`;
    this.#stickyScrolled();
  }

  /** The pinned lines' text follows the horizontal scroll; their numbers don't. */
  #stickyScrolled() {
    for (const row of this.#sticky.children) {
      row.lastChild.style.transform = `translateX(${-this.#scroller.scrollLeft}px)`;
    }
  }

  #rangesPending = false;

  #findRangesIdle() {
    if (this.#rangesPending) return;
    this.#rangesPending = true;
    const later = globalThis.requestIdleCallback ?? ((f) => setTimeout(f, 50));
    later(() => {
      this.#rangesPending = false;
      if (!this.#root.isConnected) return;
      let changed = false;
      if (!this.#ranges) {
        // Chevrons for the gutter: the lines made again.
        this.#foldingRanges();
        this.#elements.clear();
        changed = true;
      }
      // The outline needs every line highlighted: once they are.
      if (!this.#symbols && this.#engine.highlight(0)) {
        this.symbols;
        changed = true;
      }
      if (changed) this.#schedule();
    });
  }


  // Positions -------------------------------------------------------------

  /** The x of a column of a rendered line, from the content's left edge; null if not rendered. */
  #x(line, column) {
    const e = this.#elements.get(line);
    if (!e) return null;
    const left = this.#content.getBoundingClientRect().left;
    const walker = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
    let seen = 0;
    let last = null;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const length = node.data.length;
      if (column <= seen + length) {
        const range = document.createRange();
        range.setStart(node, column - seen);
        range.setEnd(node, column - seen);
        const rect = range.getClientRects()[0] ?? range.getBoundingClientRect();
        return rect.left - left;
      }
      seen += length;
      last = node;
    }
    if (last) {
      const range = document.createRange();
      range.setStart(last, last.data.length);
      range.setEnd(last, last.data.length);
      return range.getBoundingClientRect().left - left;
    }
    // An empty line: its padding.
    return e.getBoundingClientRect().left - left + parseFloat(getComputedStyle(e).paddingLeft);
  }

  /** The place under a point (client coordinates). */
  #placeAt(x, y) {
    const lh = this.#lineHeight;
    const box = this.#content.getBoundingClientRect();
    const row = Math.max(0, Math.min(this.#rowCount() - 1, Math.floor((y - box.top) / lh)));
    const line = this.#lineAt(row);
    const e = this.#elements.get(line);
    if (!e) return { line, column: 0 };
    const midY = box.top + row * lh + lh / 2;
    let node = null;
    let offset = 0;
    if (document.caretPositionFromPoint) {
      const p = document.caretPositionFromPoint(x, midY);
      node = p?.offsetNode;
      offset = p?.offset ?? 0;
    } else if (document.caretRangeFromPoint) {
      const r = document.caretRangeFromPoint(x, midY);
      node = r?.startContainer;
      offset = r?.startOffset ?? 0;
    }
    if (node && e.contains(node)) {
      const range = document.createRange();
      range.setStart(e, 0);
      range.setEnd(node, offset);
      return { line, column: Math.min(range.toString().length, this.#engine.line(line).length) };
    }
    const length = this.#engine.line(line).length;
    return { line, column: x < e.getBoundingClientRect().left + 8 ? 0 : length };
  }

  // The selections --------------------------------------------------------

  /** What a command did, shown: its edits, then the selections, a caret scrolled into view if `reveal`. */
  #sync(reveal = true) {
    const before = this.#selections;
    const edits = this.#engine.takeEdits();
    this.#selections = this.#engine.selections;
    if (edits.length > 0) this.#shown(edits);
    // Carets folded away: what hides them unfolded (as VS Code reveals them).
    for (const { head } of this.#selections) {
      if (this.#rowOf && this.#rowOf[head.line] < 0) this.unfold(head.line);
    }
    const all = this.#selections;
    const same =
      all.length === before.length &&
      all.every((s, i) => compare(s.anchor, before[i].anchor) === 0 && compare(s.head, before[i].head) === 0);
    if (!same) this.#selected();
    // A cursor added is the one to see, else the primary.
    if (reveal) this.#reveal(all[all.length > before.length ? all.length - 1 : 0].head);
  }

  /** The selections changed: drawn, and said. */
  #selected() {
    this.#drawSelection();
    this.#fillInput();
    const line = String(this.#selections[0].head.line);
    for (const number of this.#numbers.children) number.classList.toggle("hl-current", number.dataset.line === line);
    const detail = { ...this.selection, selections: this.selections };
    this.#root.dispatchEvent(new CustomEvent("selectionchange", { detail }));
  }

  /** The textarea holds the selected text, selected, for copy. */
  #fillInput() {
    if (this.#composing) return;
    const input = this.#input;
    const text = this.selectedText;
    if (input.value !== text) input.value = text;
    if (document.activeElement === input) input.select();
  }

  #drawSelection() {
    const lh = this.#lineHeight;
    const rects = [];
    const carets = [];
    const shown = (line) => this.#elements.has(line) && this.#top(line) !== null;
    const box = (className, line, x1, x2) => {
      const e = document.createElement("div");
      e.className = className;
      e.style.top = `${this.#top(line)}px`;
      if (x1 !== undefined) {
        e.style.left = `${x1}px`;
        e.style.width = `${Math.max(0, x2 - x1)}px`;
      }
      e.style.height = `${lh}px`;
      return e;
    };
    // The carets' lines, behind the text, when nothing's selected.
    const drawn = this.#selections.filter((s) => {
      const [from, to] = ends(s);
      return from.line < this.#last && to.line >= this.#first;
    });
    if (this.#selections.every(isCaret)) {
      for (const line of new Set(drawn.map((s) => s.head.line))) {
        if (shown(line)) rects.push(box("hl-current-line", line));
      }
    }
    // The bracket at each caret and its pair, boxed.
    if (this.#selections.length <= 100) {
      for (const { head } of drawn.filter(isCaret)) {
        for (const b of this.#engine.matchingBracket(head) ?? []) {
          if (!shown(b.line)) continue;
          rects.push(box("hl-bracket-match", b.line, this.#x(b.line, b.column), this.#x(b.line, b.column + b.length)));
        }
      }
    }
    for (const s of drawn) {
      const [from, to] = ends(s);
      if (!isCaret(s)) {
        for (let i = Math.max(from.line, this.#first); i <= Math.min(to.line, this.#last - 1); i++) {
          if (!shown(i)) continue;
          const x1 = this.#x(i, i === from.line ? from.column : 0);
          // A line's break shows selected as a bit more width.
          const x2 = i === to.line ? this.#x(i, to.column) : this.#x(i, this.#engine.line(i).length) + lh / 2;
          rects.push(box("", i, x1, x2));
        }
      }
      if (shown(s.head.line)) {
        const x = this.#x(s.head.line, s.head.column);
        carets.push(box("hl-editor-caret", s.head.line, x - 1, x + 1));
        if (s === this.#selections[0]) {
          // The input follows the primary caret (for IME windows).
          this.#input.style.top = `${this.#top(s.head.line)}px`;
          this.#input.style.left = `${x}px`;
        }
      }
    }
    this.#selection.replaceChildren(...rects);
    this.#carets.replaceChildren(...carets);
  }

  /** Scrolls `place` into view. */
  #reveal(place) {
    const lh = this.#lineHeight;
    const s = this.#scroller;
    const top = Math.max(0, this.#row(place.line)) * lh;
    const before = s.scrollTop;
    if (top < s.scrollTop) s.scrollTop = top;
    else if (top + lh > s.scrollTop + s.clientHeight) s.scrollTop = top + lh - s.clientHeight;
    if (s.scrollTop !== before || !this.#elements.has(place.line)) this.#render();
    const x = this.#x(place.line, place.column);
    if (x !== null) {
      const visible = s.clientWidth - this.#gutter.offsetWidth;
      if (x < s.scrollLeft) s.scrollLeft = Math.max(0, x - 20);
      else if (x > s.scrollLeft + visible - 20) s.scrollLeft = x - visible + 40;
    }
  }

  // Edits -----------------------------------------------------------------

  /** Edits made to the text, shown: lines moved, made again, highlighted. */
  #shown(edits) {
    if (edits.length > 16) {
      // Few lines are on screen: made again sooner than moved.
      this.#html.clear();
      this.#elements.clear();
    }
    for (const { from, to, text } of edits) {
      // Lines after the edit move; the edited ones are made again. (Lines
      // whose highlighting the edit changes are found when rendering.)
      const added = text.match(/\n/g)?.length ?? 0;
      const delta = added - (to.line - from.line);
      const shift = (map) => {
        const moved = new Map();
        for (const [i, v] of map) {
          if (i < from.line) moved.set(i, v);
          else if (i > to.line) moved.set(i + delta, v);
        }
        return moved;
      };
      this.#html = shift(this.#html);
      this.#elements = shift(this.#elements);
      // Folds move with their lines, and stay when their first line is edited.
      if (this.#folded.size) {
        const moved = new Set();
        for (const f of this.#folded) {
          if (f < from.line || (f === from.line && to.line === from.line && added === 0)) moved.add(f);
          else if (f > to.line) moved.add(f + delta);
        }
        this.#folded = moved;
      }
    }
    // The ranges are found again (at once if any are folded).
    this.#ranges = null;
    this.#symbols = null;
    if (this.#rows || this.#folded.size) this.#foldsChanged();
    else this.#render();
    this.#highlightIdle();
    this.#root.dispatchEvent(new CustomEvent("change", { detail: { edits } }));
  }

  #beforeInput(e) {
    if (this.#composing || e.inputType === "insertCompositionText") return;
    e.preventDefault();
    const commands = {
      insertLineBreak: ["type", { text: "\n" }],
      insertParagraph: ["type", { text: "\n" }],
      deleteContentBackward: ["deleteLeft"],
      deleteContentForward: ["deleteRight"],
      deleteWordBackward: ["deleteWordLeft"],
      deleteWordForward: ["deleteWordRight"],
      deleteSoftLineBackward: ["deleteAllLeft"],
      deleteHardLineBackward: ["deleteAllLeft"],
      deleteSoftLineForward: ["deleteAllRight"],
      deleteHardLineForward: ["deleteAllRight"],
      historyUndo: ["undo"],
      historyRedo: ["redo"],
    };
    if (e.inputType === "insertText") {
      if (e.data) this.command("type", { text: e.data });
    } else if (/^insert(ReplacementText|FromPaste|FromDrop|FromYank)$/.test(e.inputType)) {
      // Where the paste event didn't come first (a phone's paste, a drop).
      const text = e.data ?? e.dataTransfer?.getData("text/plain");
      if (text) this.replaceSelection(text);
    } else if (commands[e.inputType]) {
      // (Cut comes through its own event.)
      this.command(...commands[e.inputType]);
    }
  }

  /** Copy and cut: the selections, or the carets' lines when nothing is selected. */
  #clipboard(e, cut) {
    if (!e.clipboardData) return;
    e.preventDefault();
    const { text, pasteOnNewLine, multicursorText } = this.#engine.copy();
    e.clipboardData.setData("text/plain", text);
    const data = { version: 1, isFromEmptySelection: pasteOnNewLine, multicursorText };
    e.clipboardData.setData(CLIPBOARD, JSON.stringify(data));
    if (cut) this.command("editor.action.clipboardCutAction");
  }

  #paste(e) {
    e.preventDefault();
    const text = e.clipboardData?.getData("text/plain");
    if (!text) return;
    let data = null;
    try {
      data = JSON.parse(e.clipboardData.getData(CLIPBOARD));
    } catch {
      // Copied elsewhere.
    }
    const pieces = data?.multicursorText;
    this.command("paste", {
      text: normal(text),
      pasteOnNewLine: data?.isFromEmptySelection === true,
      multicursorText: Array.isArray(pieces) ? pieces.map((p) => normal(String(p))) : null,
    });
  }

  /** An IME composing: the textarea shows what's composed, at the caret, until it's done. */
  #compose(start, data) {
    const input = this.#input;
    if (start) {
      this.#composing = true;
      input.value = "";
      input.classList.add("hl-composing");
      return;
    }
    this.#composing = false;
    input.classList.remove("hl-composing");
    input.value = "";
    if (data) this.command("type", { text: data });
  }

  // Keys and the mouse ----------------------------------------------------

  #key(e) {
    if (this.#composing || e.isComposing || e.keyCode === 229) return;
    const bound = this.#keymap(e);
    if (!bound) return;
    if (bound !== "chord") {
      let { id } = bound;
      // Tab goes on to the next element where it can't indent.
      if ((id === "tab" || id === "outdent") && (this.#tabMoves || this.readOnly)) return;
      // Escape takes away the other cursors, then the selection, then is the page's.
      if (id === "cancelSelection") {
        if (this.#selections.length > 1) id = "removeSecondaryCursors";
        else if (isCaret(this.#selections[0])) return;
      }
      this.command(id, bound.args);
    }
    e.preventDefault();
  }

  /** A press of the mouse, on the text or on the line `numbers`, and its drag. */
  #mouseDown(e, numbers) {
    if (e.button !== 0) return;
    const count = e.detail;
    this.#point(e, count, numbers, e.shiftKey);
    const move = (m) => this.#point(m, count, numbers, true);
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  /** What VS Code does with the mouse at a place (`ViewController.dispatchMouse`), `selecting` when dragged or with Shift. */
  #point(e, count, numbers, selecting) {
    const position = this.#placeAt(e.clientX, e.clientY);
    const alt = e.altKey;
    let id;
    if (numbers) {
      if (alt) id = selecting ? "lastCursorLineSelect" : "createCursor";
      else id = selecting ? "_lineSelectDrag" : "_lineSelect";
    } else if (count >= 4) {
      id = "editor.action.selectAll";
    } else if (count === 3) {
      if (alt) id = selecting ? "lastCursorLineSelectDrag" : "lastCursorLineSelect";
      else id = selecting ? "_lineSelectDrag" : "_lineSelect";
    } else if (count === 2) {
      if (alt) id = "lastCursorWordSelect";
      else id = selecting ? "_wordSelectDrag" : "_wordSelect";
    } else if (alt) {
      if (e.ctrlKey || e.metaKey) return;
      if (e.shiftKey) {
        // A column selection, to where the mouse is, past the line's end too.
        const left = this.#lines.getBoundingClientRect().left + 4;
        const column = Math.max(0, Math.round((e.clientX - left) / this.#charWidth));
        this.command("columnSelect", { line: position.line, column, extend: true });
        return;
      }
      id = selecting ? "_lastCursorMoveToSelect" : "createCursor";
    } else {
      id = selecting ? "_moveToSelect" : "_moveTo";
    }
    this.command(id, id === "createCursor" ? { position, wholeLine: numbers } : { position });
  }
}

export { keymap, system };
