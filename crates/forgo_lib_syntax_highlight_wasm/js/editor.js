// An editor surface over forgo_lib_syntax_highlight's Document (read-only
// for now): only the lines on screen are in the page, highlighted as VS
// Code highlights them; a caret and a selection, moved by keyboard and
// mouse; copy. A hidden textarea that follows the caret takes the focus
// and the keys (and will take typing, IME and paste).
//
// Positions are { line, column }, from 0, columns in UTF-16 code units (as
// JavaScript strings count).

import { Document, stylesheet, colors } from "./index.js";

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
  opacity: 0.45; white-space: pre; }
.hl-editor-number.hl-current { opacity: 0.9; }
.hl-editor-content { position: relative; flex: auto; }
.hl-editor-lines { position: absolute; left: 0; top: 0; min-width: 100%; }
.hl-editor-line { height: var(--hl-line-height); padding: 0 16px 0 4px; white-space: pre; }
.hl-editor-selection, .hl-editor-caret { pointer-events: none; }
.hl-editor-selection { position: absolute; inset: 0; }
.hl-editor-selection > div { position: absolute;
  background-color: color-mix(in srgb, currentColor 22%, transparent); }
.hl-editor-caret { position: absolute; width: 2px; background-color: currentColor; z-index: 1;
  animation: hl-editor-blink 1.1s steps(1) infinite; }
.hl-editor:not(:focus-within) .hl-editor-caret { visibility: hidden; }
@keyframes hl-editor-blink { 50% { opacity: 0; } }
.hl-editor-input { position: absolute; width: 1px; height: 1px; padding: 0; border: 0; margin: 0;
  opacity: 0; resize: none; overflow: hidden; white-space: pre; z-index: -1; }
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

/** Characters in a word, for double-clicks and word moves. */
const WORD = /[\p{L}\p{N}_$]/u;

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

  constructor(parent, { text = "", language = "plaintext", theme = "github-dark-default" } = {}) {
    this.#doc = new Document(text, language);
    this.#theme = theme;
    insertCss("base", BASE_CSS);
    const themeClass = `hl-theme-${theme}`;
    insertCss(themeClass, stylesheet(theme, { selector: `.${themeClass}` }));

    const root = element("div", `hl-editor ${themeClass}`, parent);
    const [color, background] = colors(theme);
    root.style.color = color;
    root.style.backgroundColor = background;
    root.style.width = "100%";
    root.style.height = "100%";
    this.#root = root;
    this.#scroller = element("div", "hl-editor-scroller", root);
    this.#sizer = element("div", "hl-editor-sizer", this.#scroller);
    this.#gutter = element("div", "hl-editor-gutter", this.#sizer);
    this.#numbers = element("div", "", this.#gutter);
    this.#content = element("div", "hl-editor-content", this.#sizer);
    this.#selection = element("div", "hl-editor-selection", this.#content);
    this.#lines = element("div", "hl-editor-lines", this.#content);
    this.#caret = element("div", "hl-editor-caret", this.#content);
    const input = element("textarea", "hl-editor-input", this.#content);
    input.readOnly = true;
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

    this.#scroller.addEventListener("scroll", () => this.#schedule());
    // Focused, the textarea's text (the selection) is selected, for copy.
    input.addEventListener("focus", () => input.select());
    input.addEventListener("keydown", (e) => this.#key(e));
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
    if (from.line === to.line) {
      return this.#doc.line(from.line).slice(from.column, to.column);
    }
    const parts = [this.#doc.line(from.line).slice(from.column)];
    for (let i = from.line + 1; i < to.line; i++) parts.push(this.#doc.line(i));
    parts.push(this.#doc.line(to.line).slice(0, to.column));
    return parts.join("\n");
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
    this.#scroller.scrollTop = line * this.#lineHeight;
    this.#render();
  }

  /** Removes the editor and lets go of its document. */
  destroy() {
    cancelAnimationFrame(this.#frame);
    this.#resize?.disconnect();
    this.#root.remove();
    this.#doc.free();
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
    const first = Math.max(0, Math.floor(top / lh) - OVERSCAN);
    const last = Math.min(n, Math.ceil((top + height) / lh) + OVERSCAN);
    this.#sizer.style.height = `${n * lh}px`;
    this.#gutter.style.width = `${String(n).length + 3}ch`;
    // Lines whose highlighting changed since they were written.
    this.#takeChanged(true);
    const elements = new Map();
    const lines = [];
    const numbers = [];
    for (let i = first; i < last; i++) {
      let e = this.#elements.get(i);
      if (!e || !this.#html.has(i)) {
        e = document.createElement("div");
        e.className = "hl-editor-line";
        e.innerHTML = this.#lineHtml(i);
      }
      elements.set(i, e);
      lines.push(e);
      const number = document.createElement("div");
      number.className = i === this.#head.line ? "hl-editor-number hl-current" : "hl-editor-number";
      number.textContent = String(i + 1);
      numbers.push(number);
    }
    this.#elements = elements;
    this.#first = first;
    this.#last = last;
    this.#lines.replaceChildren(...lines);
    this.#lines.style.top = `${first * lh}px`;
    this.#numbers.replaceChildren(...numbers);
    this.#numbers.style.top = `${first * lh}px`;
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
      html = this.#doc.lineHtml(i, { format: "classes", theme: this.#theme });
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
    const line = Math.max(0, Math.min(n - 1, Math.floor((y - box.top) / lh)));
    const e = this.#elements.get(line);
    if (!e) return { line, column: 0 };
    const midY = box.top + line * lh + lh / 2;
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

  #select(anchor, head, keepGoal = false) {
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
    if (compare(from, to) !== 0) {
      const start = Math.max(from.line, this.#first);
      const end = Math.min(to.line, this.#last - 1);
      for (let i = start; i <= end; i++) {
        const x1 = this.#x(i, i === from.line ? from.column : 0);
        // A line's break shows selected as a bit more width.
        const x2 =
          i === to.line ? this.#x(i, to.column) : this.#x(i, this.#doc.line(i).length) + lh / 2;
        if (x1 === null || x2 === null) continue;
        const r = document.createElement("div");
        r.style.top = `${i * lh}px`;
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
      caret.style.top = `${this.#head.line * lh}px`;
      caret.style.left = `${x - 1}px`;
      caret.style.height = `${lh}px`;
      // The input follows the caret (for IME windows, later).
      this.#input.style.top = `${this.#head.line * lh}px`;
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
    const top = this.#head.line * lh;
    if (top < s.scrollTop) s.scrollTop = top;
    else if (top + lh > s.scrollTop + s.clientHeight) s.scrollTop = top + lh - s.clientHeight;
    this.#render();
    const x = this.#x(this.#head.line, this.#head.column);
    if (x !== null) {
      const gutter = this.#gutter.offsetWidth;
      const visible = s.clientWidth - gutter;
      if (x < s.scrollLeft) s.scrollLeft = Math.max(0, x - 20);
      else if (x > s.scrollLeft + visible - 20) s.scrollLeft = x - visible + 40;
    }
  }

  // Keys and the mouse ----------------------------------------------------

  #key(e) {
    const mod = isMac ? e.metaKey : e.ctrlKey;
    const word = isMac ? e.altKey : e.ctrlKey;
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
        const line = h.line + delta;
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
