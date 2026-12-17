// An editor surface over forgo_lib_syntax_highlight's Document: only the
// lines on screen are in the page, highlighted as VS Code highlights them
// as the text is edited; a caret and a selection, moved by keyboard and
// mouse; typing, IME, cut, copy, paste, undo and redo. A hidden textarea
// that follows the caret takes the focus, the keys and the input.
//
// Positions are { line, column }, from 0, columns in UTF-16 code units (as
// JavaScript strings count).

import { Document, stylesheet, colors, editorColors } from "./index.js";

/** Lines rendered beyond the screen, above and below. */
const OVERSCAN = 8;
/** Milliseconds of highlighting per idle slice. */
const SLICE = 6;

const BASE_CSS = `
.hl-editor { position: relative; overflow: hidden; outline: none;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace;
  font-size: 13px; line-height: 1.5; tab-size: 4; cursor: text; }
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
.hl-editor-selection, .hl-editor-caret { pointer-events: none; }
.hl-editor-selection { position: absolute; inset: 0; }
.hl-editor-selection > div { position: absolute;
  background-color: var(--hl-selection, color-mix(in srgb, currentColor 22%, transparent)); }
.hl-editor-selection > .hl-current-line { left: 0; right: 0; background-color: var(--hl-current-line, transparent); }
.hl-editor-selection > .hl-bracket-match { box-sizing: border-box; background-color: var(--hl-match-background, transparent);
  border: 1px solid var(--hl-match-border, color-mix(in srgb, currentColor 50%, transparent)); }
.hl-editor-caret { position: absolute; width: 2px; background-color: var(--hl-caret, currentColor); z-index: 1;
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

const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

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

/** Characters in a word, for double-clicks and word moves. */
const WORD = /[\p{L}\p{N}_$]/u;

/** Typing within this many milliseconds is one step to undo. */
const GROUP = 1000;

/** Where `text` inserted at `p` ends. */
function advance(p, text) {
  const lines = text.split("\n");
  if (lines.length === 1) return { line: p.line, column: p.column + text.length };
  return { line: p.line + lines.length - 1, column: lines[lines.length - 1].length };
}

/**
 * An editor over a text: `new Editor(parent, { text, language, theme })`.
 * The parent sets its size (it fills it).
 */
export class Editor {
  #doc;
  #theme;
  #root;
  #scroller;
  #sizer;
  #gutter;
  #numbers;
  #content;
  #selection;
  #lines;
  #caret;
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
  #anchor = { line: 0, column: 0 };
  #head = { line: 0, column: 0 };
  /** The column vertical moves aim for. */
  #goal = null;
  #idle = false;
  #frame = 0;
  #resize;
  #drag = null;
  #readOnly;
  #indent;
  /** Edits done and undone: { from, removed, inserted, before, after, kind, time }. */
  #done = [];
  #undone = [];
  #composing = false;
  #language;
  /** Lines pinned at the top (sticky scroll), and whether it's on. */
  #sticky;
  #stickyOn;
  /** Closing characters the editor put in, to type over or delete with their opening. */
  #closed = [];
  /** The first lines of the ranges folded. */
  #folded = new Set();
  /** The ranges that fold (`{ start, end }`), or null to find again. */
  #ranges = null;
  /** The outline (`Document.symbols`), or null to find again. */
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
    } = {},
  ) {
    this.#stickyOn = stickyScroll;
    this.#doc = new Document(text.replace(/\r\n?/g, "\n"), language);
    this.#language = language;
    this.#readOnly = readOnly;
    this.#indent = indent;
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
    this.#caret = element("div", "hl-editor-caret", this.#content);
    const input = element("textarea", "hl-editor-input", this.#content);
    input.readOnly = readOnly;
    input.spellcheck = false;
    input.setAttribute("autocomplete", "off");
    input.setAttribute("autocapitalize", "off");
    input.setAttribute("aria-label", "Code");
    input.setAttribute("aria-multiline", "true");
    this.#input = input;

    // The line height, from a line as the stylesheet sets it.
    const probe = element("div", "hl-editor-line", this.#lines);
    probe.textContent = "x";
    this.#lineHeight = probe.getBoundingClientRect().height || 20;
    probe.remove();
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
    this.#content.addEventListener("mousedown", (e) => this.#mouseDown(e));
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

  /** The Document shown. */
  get document() {
    return this.#doc;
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
    const doc = new Document(this.#doc.text, name);
    this.#doc.free();
    this.#doc = doc;
    this.#language = name;
    this.#html.clear();
    this.#elements.clear();
    this.#render();
    this.#highlightIdle();
  }

  /** The whole text. */
  get text() {
    return this.#doc.text;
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

  /** The selection: where it started (anchor) and where the caret is (head). */
  get selection() {
    return { anchor: { ...this.#anchor }, head: { ...this.#head } };
  }

  /** The selected text. */
  get selectedText() {
    const [from, to] = this.#ordered();
    return this.#between(from, to);
  }

  /** Whether it can't be edited. */
  get readOnly() {
    return this.#readOnly;
  }

  set readOnly(value) {
    this.#readOnly = Boolean(value);
    this.#input.readOnly = this.#readOnly;
  }

  /** Replaces the selection with `text` (as pasting it does). */
  replaceSelection(text) {
    this.#insert(text, "paste");
  }

  /** Replaces the whole text (a step to undo). */
  setText(text) {
    this.#apply({ line: 0, column: 0 }, this.#end(), text, "set");
  }

  /** Undoes the last edit; whether there was one. */
  undo() {
    const step = this.#done.pop();
    if (!step) return false;
    const end = advance(step.from, step.inserted);
    this.#change(step.from, end, step.removed);
    this.#undone.push(step);
    this.#select(step.before.anchor, step.before.head);
    this.#reveal();
    return true;
  }

  /** Does again the last edit undone; whether there was one. */
  redo() {
    const step = this.#undone.pop();
    if (!step) return false;
    const end = advance(step.from, step.removed);
    this.#change(step.from, end, step.inserted);
    this.#done.push(step);
    this.#select(step.after.anchor, step.after.head);
    this.#reveal();
    return true;
  }

  /** Selects from `anchor` to `head` (a caret, if only `anchor`), and scrolls the caret into view. */
  setSelection(anchor, head = anchor) {
    this.#select(this.#clamp(anchor), this.#clamp(head));
    this.#reveal();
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
    this.#doc.free();
  }

  /** The ranges of lines that fold: `{ start, end }`, the start shown. */
  get foldingRanges() {
    return this.#foldingRanges();
  }

  /** The document's outline: its functions, classes, types and headings (see `Document.symbols`). */
  get symbols() {
    this.#symbols ??= this.#doc.symbols(this.#indent.startsWith("\t") ? 4 : this.#indent.length);
    return this.#symbols;
  }

  /** The first lines of the ranges folded. */
  get folded() {
    return [...this.#folded].sort((a, b) => a - b);
  }

  /** Folds the range starting at `line` (or the innermost containing it). */
  fold(line = this.#head.line) {
    const range =
      this.#foldingRanges().find((r) => r.start === line) ??
      this.#foldingRanges()
        .filter((r) => r.start < line && line <= r.end && !this.#folded.has(r.start))
        .at(-1);
    if (!range) return false;
    this.#folded.add(range.start);
    this.#foldsChanged();
    // The caret out of what's hidden.
    if (this.#head.line > range.start && this.#head.line <= range.end) {
      const p = { line: range.start, column: this.#doc.line(range.start).length };
      this.#select(p, p);
    }
    return true;
  }

  /** Unfolds the range starting at `line` (or every one folded around it). */
  unfold(line = this.#head.line) {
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
    const p = this.#clamp({ line: this.#lineAt(this.#row(this.#head.line)), column: 0 });
    this.#select(p, p);
  }

  /** Unfolds every range. */
  unfoldAll() {
    this.#folded.clear();
    this.#foldsChanged();
  }

  #foldingRanges() {
    this.#ranges ??= this.#doc.foldingRanges(this.#indent.startsWith("\t") ? 4 : this.#indent.length);
    return this.#ranges;
  }

  /** The rows again after folding or unfolding, and the lines rendered again. */
  #foldsChanged() {
    const n = this.#doc.lineCount;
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
        if (this.#folded.has(i)) hiddenTo = Math.max(hiddenTo, ends.get(i));
      }
      this.#rows = this.#folded.size ? rows : null;
      this.#rowOf = this.#folded.size ? rowOf : null;
    }
    this.#elements.clear();
    this.#render();
  }

  /** A line's row on screen (-1 if folded away). */
  #row(line) {
    return this.#rowOf ? this.#rowOf[line] : line;
  }

  /** The line on a row. */
  #lineAt(row) {
    if (!this.#rows) return Math.max(0, Math.min(this.#doc.lineCount - 1, row));
    return this.#rows[Math.max(0, Math.min(this.#rows.length - 1, row))];
  }

  #rowCount() {
    return this.#rows ? this.#rows.length : this.#doc.lineCount;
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
    const n = this.#doc.lineCount;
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
    if (last > first) this.#doc.lineHtml(last - 1, { format: "classes", theme: this.#theme });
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
      number.className = i === this.#head.line ? "hl-editor-number hl-current" : "hl-editor-number";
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
    if (!this.#ranges || (!this.#symbols && this.#doc.highlight(0))) this.#findRangesIdle();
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
      html = this.#doc.lineHtml(i, { format: "classes", theme: this.#theme, brackets: true });
      this.#html.set(i, html);
    }
    return html;
  }

  /** Forgets the HTML of lines whose highlighting changed (if `forget`). */
  #takeChanged(forget) {
    const changed = this.#doc.changed();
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
      while (!done && performance.now() - start < SLICE) done = this.#doc.highlight(64);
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
        const p = { line, column: this.#doc.line(line).length };
        this.#select(p, p);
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
      if (!this.#symbols && this.#doc.highlight(0)) {
        this.symbols;
        changed = true;
      }
      if (changed) this.#schedule();
    });
  }


  // Positions -------------------------------------------------------------

  #clamp(p) {
    const line = Math.max(0, Math.min(this.#doc.lineCount - 1, p.line));
    const length = this.#doc.line(line).length;
    let column = Math.max(0, Math.min(length, p.column));
    // Not inside a surrogate pair.
    const text = this.#doc.line(line);
    if (column > 0 && column < length && /[\uDC00-\uDFFF]/.test(text[column])) column--;
    return { line, column };
  }

  #ordered() {
    return compare(this.#anchor, this.#head) <= 0 ? [this.#anchor, this.#head] : [this.#head, this.#anchor];
  }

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
    const n = this.#doc.lineCount;
    const row = Math.max(0, Math.min(this.#rowCount() - 1, Math.floor((y - box.top) / lh)));
    const line = this.#lineAt(row);
    void n;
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
      return this.#clamp({ line, column: range.toString().length });
    }
    const length = this.#doc.line(line).length;
    return { line, column: x < e.getBoundingClientRect().left + 8 ? 0 : length };
  }

  // The selection ---------------------------------------------------------

  #select(anchor, head, keepGoal = false, keystroke = false) {
    // A caret folded away: what hides it unfolded (as VS Code reveals it).
    if (this.#rowOf && this.#rowOf[head.line] < 0) this.unfold(head.line);
    if (!keystroke) this.#closed = this.#closed.filter((c) => c.line === head.line && c.column >= head.column);
    this.#anchor = anchor;
    this.#head = head;
    if (!keepGoal) this.#goal = null;
    this.#drawSelection();
    // The textarea holds the selected text, selected, for copy.
    const input = this.#input;
    const text = compare(anchor, head) === 0 ? "" : this.selectedText;
    if (input.value !== text) input.value = text;
    if (document.activeElement === input) input.select();
    let line = this.#first;
    for (const number of this.#numbers.children) {
      number.classList.toggle("hl-current", line === head.line);
      line++;
    }
    this.#root.dispatchEvent(new CustomEvent("selectionchange", { detail: this.selection }));
  }

  #drawSelection() {
    const lh = this.#lineHeight;
    const [from, to] = this.#ordered();
    const rects = [];
    if (compare(from, to) === 0 && this.#elements.has(from.line)) {
      // The caret's line, behind the text.
      const line = document.createElement("div");
      line.className = "hl-current-line";
      line.style.top = `${this.#top(from.line)}px`;
      line.style.height = `${lh}px`;
      rects.push(line);
    }
    // The bracket at the caret and its pair, boxed.
    // (During an edit the caret may not have moved yet: its place clamped.)
    for (const b of this.#doc.matchingBracket(this.#clamp(this.#head)) ?? []) {
      const x1 = this.#x(b.line, b.column);
      const x2 = this.#x(b.line, b.column + b.length);
      if (x1 === null || x2 === null || this.#top(b.line) === null) continue;
      const box = document.createElement("div");
      box.className = "hl-bracket-match";
      box.style.top = `${this.#top(b.line)}px`;
      box.style.left = `${x1}px`;
      box.style.width = `${x2 - x1}px`;
      box.style.height = `${lh}px`;
      rects.push(box);
    }
    if (compare(from, to) !== 0) {
      const start = Math.max(from.line, this.#first);
      const end = Math.min(to.line, this.#last - 1);
      for (let i = start; i <= end; i++) {
        const x1 = this.#x(i, i === from.line ? from.column : 0);
        // A line's break shows selected as a bit more width.
        const x2 =
          i === to.line ? this.#x(i, to.column) : this.#x(i, this.#doc.line(i).length) + lh / 2;
        if (x1 === null || x2 === null || this.#top(i) === null) continue;
        const r = document.createElement("div");
        r.style.top = `${this.#top(i)}px`;
        r.style.left = `${x1}px`;
        r.style.width = `${Math.max(0, x2 - x1)}px`;
        r.style.height = `${lh}px`;
        rects.push(r);
      }
    }
    this.#selection.replaceChildren(...rects);
    const x = this.#x(this.#head.line, this.#head.column);
    const caret = this.#caret;
    if (x === null) {
      caret.style.display = "none";
    } else {
      caret.style.display = "";
      caret.style.top = `${this.#top(this.#head.line)}px`;
      caret.style.left = `${x - 1}px`;
      caret.style.height = `${lh}px`;
      // The input follows the caret (for IME windows, later).
      this.#input.style.top = `${this.#top(this.#head.line)}px`;
      this.#input.style.left = `${x}px`;
      // Restart the blink.
      caret.style.animation = "none";
      void caret.offsetWidth;
      caret.style.animation = "";
    }
  }

  /** Scrolls the caret into view. */
  #reveal() {
    const lh = this.#lineHeight;
    const s = this.#scroller;
    const top = Math.max(0, this.#row(this.#head.line)) * lh;
    const before = s.scrollTop;
    if (top < s.scrollTop) s.scrollTop = top;
    else if (top + lh > s.scrollTop + s.clientHeight) s.scrollTop = top + lh - s.clientHeight;
    if (s.scrollTop !== before || !this.#elements.has(this.#head.line)) this.#render();
    const x = this.#x(this.#head.line, this.#head.column);
    if (x !== null) {
      const gutter = this.#gutter.offsetWidth;
      const visible = s.clientWidth - gutter;
      if (x < s.scrollLeft) s.scrollLeft = Math.max(0, x - 20);
      else if (x > s.scrollLeft + visible - 20) s.scrollLeft = x - visible + 40;
    }
  }

  // Edits -----------------------------------------------------------------

  /** The text from `from` to `to` (in order). */
  #between(from, to) {
    if (from.line === to.line) return this.#doc.line(from.line).slice(from.column, to.column);
    const parts = [this.#doc.line(from.line).slice(from.column)];
    for (let i = from.line + 1; i < to.line; i++) parts.push(this.#doc.line(i));
    parts.push(this.#doc.line(to.line).slice(0, to.column));
    return parts.join("\n");
  }

  /** The document edited, and shown again: no history. */
  #change(from, to, text) {
    this.#doc.edit(from, to, text);
    this.#shown(from, to, text);
  }

  /** An edit made to the document, shown: lines moved, made again, highlighted. */
  #shown(from, to, text) {
    // Closings put in by the editor move with the text on their line.
    const oneLine = from.line === to.line && !text.includes("\n");
    this.#closed = oneLine
      ? this.#closed
          .filter((c) => c.line !== from.line || c.column < from.column || c.column >= to.column)
          .map((c) =>
            c.line === from.line && c.column >= to.column
              ? { line: c.line, column: c.column + text.length - (to.column - from.column) }
              : c,
          )
      : [];
    // Lines after the edit move; the edited ones are made again. (Lines
    // whose highlighting the edit changes are found when rendering.)
    const delta = (text.match(/\n/g)?.length ?? 0) - (to.line - from.line);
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
    // Folds move with their lines; ranges are found again (at once if any are folded).
    if (this.#folded.size) {
      const moved = new Set();
      for (const f of this.#folded) {
        if (f < from.line) moved.add(f);
        else if (f > to.line) moved.add(f + delta);
      }
      this.#folded = moved;
      this.#ranges = null;
      this.#foldsChanged();
    } else {
      this.#ranges = null;
      this.#render();
    }
    this.#symbols = null;
    this.#highlightIdle();
    this.#root.dispatchEvent(new CustomEvent("change", { detail: { from, to, text } }));
  }

  /** Replaces `from`..`to` with `text`, as a step to undo, and puts the caret after it. */
  #apply(from, to, text, kind) {
    if (this.#readOnly) return;
    text = text.replace(/\r\n?/g, "\n");
    const removed = this.#between(from, to);
    if (removed === "" && text === "") return;
    const before = this.selection;
    this.#change(from, to, text);
    const end = advance(from, text);
    const after = { anchor: end, head: end };
    this.#undone = [];
    const last = this.#done[this.#done.length - 1];
    const now = Date.now();
    if (
      kind === "type" &&
      last?.kind === "type" &&
      removed === "" &&
      !text.includes("\n") &&
      now - last.time < GROUP &&
      compare(advance(last.from, last.inserted), from) === 0
    ) {
      // Typing on: one step.
      last.inserted += text;
      last.after = after;
      last.time = now;
    } else {
      this.#done.push({ from, removed, inserted: text, before, after, kind, time: now });
    }
    this.#select(end, end);
    this.#reveal();
  }

  /** A keystroke the document made (`typing`, `enter`, …): shown, a step to undo, the selection after it. */
  #keystroke(k, kind) {
    if (!k) return;
    const before = this.selection;
    const { from, to, text, removed } = k;
    this.#shown(from, to, text);
    if (k.closed) this.#closed.push(k.closed);
    this.#undone = [];
    const last = this.#done[this.#done.length - 1];
    const now = Date.now();
    const after = { anchor: k.anchor, head: k.head };
    if (
      kind === "type" &&
      last?.kind === "type" &&
      removed === "" &&
      !k.closed &&
      text.length === 1 &&
      now - last.time < GROUP &&
      compare(advance(last.from, last.inserted), from) === 0
    ) {
      last.inserted += text;
      last.after = after;
      last.time = now;
    } else {
      this.#done.push({ from, removed, inserted: text, before, after, kind, time: now });
    }
    this.#select(k.anchor, k.head, false, true);
    this.#reveal();
  }

  /** Typed text: as the language types it (pairs closed, closings typed over, selections wrapped). */
  #type(text) {
    if (this.#readOnly) return;
    this.#keystroke(this.#doc.typing(this.#anchor, this.#head, text, this.#closed), "type");
  }

  /** Replaces the selection with `text`. */
  #insert(text, kind) {
    const [from, to] = this.#ordered();
    this.#apply(from, to, text, kind);
  }

  /** Deletes the selection, or from the caret to `to` (a place before or after it). */
  #delete(to) {
    const [from, end] = this.#ordered();
    if (compare(from, end) !== 0) {
      this.#apply(from, end, "", "delete");
      return;
    }
    const target = this.#clamp(to);
    const [a, b] = compare(target, this.#head) < 0 ? [target, this.#head] : [this.#head, target];
    this.#apply(a, b, "", "delete");
  }

  /** The place one character before `p` (a line's end before its start). */
  #before(p) {
    if (p.column > 0) {
      const text = this.#doc.line(p.line);
      const step = p.column > 1 && /[\uDC00-\uDFFF]/.test(text[p.column - 1]) ? 2 : 1;
      return { line: p.line, column: p.column - step };
    }
    return p.line > 0 ? { line: p.line - 1, column: this.#doc.line(p.line - 1).length } : p;
  }

  /** The place one character after `p` (the next line's start after its end). */
  #after(p) {
    const text = this.#doc.line(p.line);
    if (p.column < text.length) {
      const step = /[\uD800-\uDBFF]/.test(text[p.column]) ? 2 : 1;
      return { line: p.line, column: p.column + step };
    }
    return p.line + 1 < this.#doc.lineCount ? { line: p.line + 1, column: 0 } : p;
  }

  /** A line break, indented as the language's on-enter rules and brackets say. */
  #newline() {
    if (this.#readOnly) return;
    this.#keystroke(this.#doc.enter(this.#anchor, this.#head, this.#indent), "newline");
  }

  /** Backspace: a pair the editor closed deleted whole, indentation back to the last stop. */
  #backspace() {
    if (this.#readOnly) return;
    const size = this.#indent.startsWith("\t") ? 1 : this.#indent.length;
    this.#keystroke(this.#doc.backspace(this.#anchor, this.#head, this.#closed, size), "delete");
  }

  /** The selected lines commented, or uncommented. */
  #toggleComment() {
    if (this.#readOnly) return;
    this.#keystroke(this.#doc.toggleLineComment(this.#anchor, this.#head), "comment");
  }

  /** Tab: the selected lines indented, or indentation to the next stop. */
  #tab(outdent) {
    const [from, to] = this.#ordered();
    if (!outdent && from.line === to.line) {
      const unit = this.#indent;
      const text = unit.startsWith("\t") ? "\t" : " ".repeat(unit.length - (from.column % unit.length));
      this.#insert(text, "type");
      return;
    }
    // Every line the selection touches (not a last one it only starts).
    const last = to.column === 0 && to.line > from.line ? to.line - 1 : to.line;
    const lines = [];
    for (let i = from.line; i <= last; i++) {
      const text = this.#doc.line(i);
      if (outdent) {
        const lead = text.length - text.trimStart().length;
        const take = text.startsWith("\t") ? 1 : Math.min(lead, this.#indent.length);
        lines.push(text.slice(take));
      } else {
        lines.push(text.length > 0 ? this.#indent + text : text);
      }
    }
    const start = { line: from.line, column: 0 };
    const end = { line: last, column: this.#doc.line(last).length };
    const anchor = this.#anchor;
    const head = this.#head;
    const shift = (p) => {
      if (p.line < from.line || p.line > last) return p;
      const before = this.#doc.line(p.line).length;
      const after = lines[p.line - from.line].length;
      return { line: p.line, column: Math.max(0, p.column + after - before) };
    };
    const [a, h] = [shift(anchor), shift(head)];
    this.#apply(start, end, lines.join("\n"), "indent");
    this.#select(this.#clamp(a), this.#clamp(h));
  }

  #beforeInput(e) {
    if (this.#composing || e.inputType === "insertCompositionText") return;
    e.preventDefault();
    if (this.#readOnly) return;
    switch (e.inputType) {
      case "insertText":
        if (e.data) this.#type(e.data);
        break;
      case "insertReplacementText":
        if (e.data) this.#insert(e.data, "type");
        break;
      case "insertLineBreak":
      case "insertParagraph":
        this.#newline();
        break;
      case "deleteContentBackward":
        this.#backspace();
        break;
      case "deleteContentForward":
        this.#delete(this.#after(this.#head));
        break;
      case "deleteWordBackward":
        this.#delete(this.#wordLeft(this.#head));
        break;
      case "deleteWordForward":
        this.#delete(this.#wordRight(this.#head));
        break;
      case "deleteSoftLineBackward":
      case "deleteHardLineBackward":
        this.#delete({ line: this.#head.line, column: 0 });
        break;
      case "insertFromPaste":
      case "insertFromDrop":
      case "insertFromYank": {
        // Where the paste event didn't come first (a phone's paste, a drop).
        const text = e.data ?? e.dataTransfer?.getData("text/plain");
        if (text) this.#insert(text, "paste");
        break;
      }
      case "historyUndo":
        this.undo();
        break;
      case "historyRedo":
        this.redo();
        break;
      default:
        // Cut comes through its own event.
        break;
    }
  }

  /** Copy and cut: the selection, or the caret's line when nothing is selected. */
  #clipboard(e, cut) {
    if (!e.clipboardData) return;
    e.preventDefault();
    const [from, to] = this.#ordered();
    let text;
    let range;
    if (compare(from, to) !== 0) {
      text = this.selectedText;
      range = [from, to];
    } else {
      const line = from.line;
      text = `${this.#doc.line(line)}\n`;
      const next = line + 1 < this.#doc.lineCount ? { line: line + 1, column: 0 } : this.#end();
      range = [{ line, column: 0 }, next];
    }
    e.clipboardData.setData("text/plain", text);
    if (cut && !this.#readOnly) this.#apply(range[0], range[1], "", "cut");
  }

  #paste(e) {
    e.preventDefault();
    const text = e.clipboardData?.getData("text/plain");
    if (text) this.#insert(text, "paste");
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
    if (data) this.#type(data);
  }

  // Keys and the mouse ----------------------------------------------------

  #key(e) {
    if (this.#composing || e.isComposing || e.keyCode === 229) return;
    const mod = isMac ? e.metaKey : e.ctrlKey;
    const word = isMac ? e.altKey : e.ctrlKey;
    if (this.#editKey(e, mod, word)) {
      e.preventDefault();
      return;
    }
    let head = null;
    const h = this.#head;
    const n = this.#doc.lineCount;
    const text = this.#doc.line(h.line);
    const collapse = !e.shiftKey && compare(this.#anchor, this.#head) !== 0;
    const [from, to] = this.#ordered();
    let keepGoal = false;
    switch (e.key) {
      case "ArrowLeft":
        if (collapse) head = from;
        else if (mod && isMac) head = { line: h.line, column: 0 };
        else if (word) head = this.#wordLeft(h);
        else if (h.column > 0) head = this.#clamp({ line: h.line, column: h.column - 1 });
        else if (h.line > 0) head = { line: h.line - 1, column: this.#doc.line(h.line - 1).length };
        else head = h;
        break;
      case "ArrowRight":
        if (collapse) head = to;
        else if (mod && isMac) head = { line: h.line, column: text.length };
        else if (word) head = this.#wordRight(h);
        else if (h.column < text.length) {
          const step = /[\uD800-\uDBFF]/.test(text[h.column]) ? 2 : 1;
          head = { line: h.line, column: h.column + step };
        } else if (h.line + 1 < n) head = { line: h.line + 1, column: 0 };
        else head = h;
        break;
      case "ArrowUp":
      case "ArrowDown":
      case "PageUp":
      case "PageDown": {
        if (mod && isMac && e.key.startsWith("Arrow")) {
          head = e.key === "ArrowUp" ? { line: 0, column: 0 } : this.#end();
          break;
        }
        const page = Math.max(1, Math.floor(this.#scroller.clientHeight / this.#lineHeight) - 1);
        const delta = { ArrowUp: -1, ArrowDown: 1, PageUp: -page, PageDown: page }[e.key];
        this.#goal ??= h.column;
        const row = this.#row(h.line) + delta;
        const line = row < 0 ? -1 : row >= this.#rowCount() ? n : this.#lineAt(row);
        if (line < 0) head = { line: 0, column: 0 };
        else if (line >= n) head = this.#end();
        else {
          head = this.#clamp({ line, column: this.#goal });
          keepGoal = true;
        }
        if (e.key.startsWith("Page")) this.#scroller.scrollTop += delta * this.#lineHeight;
        break;
      }
      case "Home": {
        if (mod) {
          head = { line: 0, column: 0 };
          break;
        }
        // The first non-blank, then the line's start.
        const indent = text.length - text.trimStart().length;
        head = { line: h.line, column: h.column === indent ? 0 : indent };
        break;
      }
      case "End":
        head = mod ? this.#end() : { line: h.line, column: text.length };
        break;
      case "a":
      case "A":
        if (!mod) return;
        e.preventDefault();
        this.#select({ line: 0, column: 0 }, this.#end());
        return;
      default:
        // Copy, and the rest, as the textarea does them.
        return;
    }
    e.preventDefault();
    const anchor = e.shiftKey ? this.#anchor : head;
    this.#select(anchor, head, keepGoal);
    this.#reveal();
  }

  /** Keys that edit; whether `e` was one. */
  #editKey(e, mod, word) {
    const key = e.key;
    if (mod && (key === "z" || key === "Z")) {
      if (e.shiftKey) this.redo();
      else this.undo();
      return true;
    }
    if (mod && !isMac && (key === "y" || key === "Y")) {
      this.redo();
      return true;
    }
    const foldKey = isMac ? e.metaKey && e.altKey : e.ctrlKey && e.shiftKey;
    if (foldKey && (e.code === "BracketLeft" || key === "[" || key === "{")) {
      this.fold();
      return true;
    }
    if (foldKey && (e.code === "BracketRight" || key === "]" || key === "}")) {
      this.unfold();
      return true;
    }
    if (mod && key === "/") {
      this.#toggleComment();
      return true;
    }
    if (this.#readOnly) return false;
    switch (key) {
      case "Enter":
        if (mod || e.altKey) return false;
        this.#newline();
        return true;
      case "Tab":
        if (mod || e.altKey) return false;
        this.#tab(e.shiftKey);
        return true;
      case "Backspace":
        if (mod && isMac) this.#delete({ line: this.#head.line, column: 0 });
        else if (word) this.#delete(this.#wordLeft(this.#head));
        else this.#backspace();
        return true;
      case "Delete":
        if (word) this.#delete(this.#wordRight(this.#head));
        else this.#delete(this.#after(this.#head));
        return true;
      default:
        return false;
    }
  }

  #end() {
    const last = this.#doc.lineCount - 1;
    return { line: last, column: this.#doc.line(last).length };
  }

  #wordLeft(p) {
    if (p.column === 0) {
      return p.line > 0 ? { line: p.line - 1, column: this.#doc.line(p.line - 1).length } : p;
    }
    const text = this.#doc.line(p.line);
    let c = p.column;
    while (c > 0 && !WORD.test(text[c - 1])) c--;
    while (c > 0 && WORD.test(text[c - 1])) c--;
    return { line: p.line, column: c };
  }

  #wordRight(p) {
    const text = this.#doc.line(p.line);
    if (p.column === text.length) {
      return p.line + 1 < this.#doc.lineCount ? { line: p.line + 1, column: 0 } : p;
    }
    let c = p.column;
    while (c < text.length && !WORD.test(text[c])) c++;
    while (c < text.length && WORD.test(text[c])) c++;
    return { line: p.line, column: c };
  }

  #mouseDown(e) {
    if (e.button !== 0) return;
    const at = this.#placeAt(e.clientX, e.clientY);
    if (e.detail === 2) {
      // A word.
      const text = this.#doc.line(at.line);
      let a = at.column;
      let b = at.column;
      while (a > 0 && WORD.test(text[a - 1])) a--;
      while (b < text.length && WORD.test(text[b])) b++;
      this.#select({ line: at.line, column: a }, { line: at.line, column: b });
      return;
    }
    if (e.detail >= 3) {
      // A line, with its break.
      const next = at.line + 1 < this.#doc.lineCount ? { line: at.line + 1, column: 0 } : this.#end();
      this.#select({ line: at.line, column: 0 }, next);
      return;
    }
    this.#select(e.shiftKey ? this.#anchor : at, at);
    const move = (m) => {
      this.#select(this.#anchor, this.#placeAt(m.clientX, m.clientY));
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      this.#drag = null;
    };
    this.#drag = move;
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }
}
