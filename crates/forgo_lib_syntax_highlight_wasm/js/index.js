// forgo_lib_syntax_highlight in the browser: code coloured as VS Code
// colours it, from WebAssembly. A wrapper over the wasm-bindgen module
// (`highlight.js`, made by scripts/build.sh).

import init, * as wasm from "./highlight.js";

let ready;

/**
 * Loads the WebAssembly (from beside this file, or `source`: a URL, a
 * Response, bytes or a WebAssembly.Module). Call it once, and wait for it,
 * before the rest.
 */
export function load(source) {
  ready ??= init(source === undefined ? undefined : { module_or_path: source });
  return ready;
}

/** Loads the WebAssembly from its bytes, at once (as in Node). */
export function loadSync(bytes) {
  wasm.initSync({ module: bytes });
  ready = Promise.resolve();
}

const DEFAULTS = {
  theme: "github-dark-default",
  format: "inline",
  pre: true,
  lines: false,
};

/**
 * `code` highlighted as `language` (a name, alias or extension: "rust",
 * "js", "py"): HTML with inline styles by default, scope classes
 * (`format: "classes"`, with `stylesheet`), Pygments' classes ("short"),
 * or ANSI for a terminal ("ansi").
 */
export function highlight(code, language, options = {}) {
  const o = { ...DEFAULTS, ...options };
  return wasm.highlight(code, language, o.format, o.theme, o.pre, o.lines);
}

/** A stylesheet colouring HTML with classes as `theme` does. */
export function stylesheet(theme = DEFAULTS.theme, { format = "classes", selector = "" } = {}) {
  return wasm.stylesheet(theme, format, selector);
}

/** The languages that can be highlighted now. */
export function languages() {
  return wasm.languages();
}

/** The built-in themes. */
export function themes() {
  return wasm.themes();
}

/**
 * An editor's colours with a theme, as VS Code draws it: `{ name: color }`
 * (the theme's, or VS Code's defaults), with `bracket.0`, `bracket.1`, …
 * for the bracket colours in turn.
 */
export function editorColors(theme = DEFAULTS.theme) {
  const v = wasm.editorColors(theme);
  const out = {};
  for (let i = 0; i + 1 < v.length; i += 2) out[v[i]] = v[i + 1];
  return out;
}

/** A theme's default text and background colours: `[color, background]` (`#rrggbb`). */
export function colors(theme = DEFAULTS.theme) {
  return wasm.colors(theme);
}

/** Adds a language configuration (VS Code's language-configuration.json, text or object) to a grammar added under `name`. */
export function addConfiguration(name, configuration) {
  const json = typeof configuration === "string" ? configuration : JSON.stringify(configuration);
  wasm.addConfiguration(name, json);
}

/** Adds a TextMate grammar (JSON text or object): its scope name. */
export function addGrammar(grammar, names = []) {
  const json = typeof grammar === "string" ? grammar : JSON.stringify(grammar);
  return wasm.addGrammar(json, names);
}

const GRAMMARS = new URL("./grammars/", import.meta.url);

/**
 * Fetches the grammar of `scope`, and the grammars it includes, from
 * `base` (the package's grammars/), and adds them. A grammar that can't be
 * fetched is left out: its rules don't apply.
 */
export async function loadGrammar(scope, { base = GRAMMARS, names = [], fetch = globalThis.fetch } = {}) {
  const seen = new Set();
  let todo = [scope];
  while (todo.length > 0) {
    const next = [];
    for (const s of todo) {
      if (seen.has(s)) continue;
      seen.add(s);
      const response = await fetch(new URL(`${s}.json`, base));
      if (!response.ok) continue;
      wasm.addGrammar(await response.text(), s === scope ? names : []);
      next.push(...wasm.missing(s));
    }
    todo = next.filter((s) => !seen.has(s));
  }
  return scope;
}

let manifest;

/**
 * Fetches and adds the grammar of a VS Code language by its id, alias or
 * extension ("python", "py"), and its language configuration, from the
 * package's grammars/: the language's id, or null if there's none such.
 */
export async function loadLanguage(name, { base = GRAMMARS, fetch = globalThis.fetch } = {}) {
  manifest ??= await (await fetch(new URL("languages.json", base))).json();
  const n = name.toLowerCase();
  const found = manifest.find(
    (l) =>
      l.id === n ||
      l.aliases.some((a) => a.toLowerCase() === n) ||
      l.extensions.some((e) => e.toLowerCase() === `.${n}`),
  );
  if (!found) return null;
  const names = [found.id, ...found.aliases, ...found.extensions.map((e) => e.slice(1))];
  await loadGrammar(found.scope, { base, names, fetch });
  // How VS Code edits it: pairs, on-enter rules, comments.
  if (found.configuration) {
    const response = await fetch(new URL(`configurations/${found.configuration}`, base));
    if (response.ok) wasm.addConfiguration(found.id, await response.text());
  }
  return found.id;
}

/**
 * Highlights an element's text in place. Its language is
 * `options.language`, or its `language-xxx` class (or its parent's).
 * With `mode: "ranges"`, where the browser has the CSS Custom Highlight
 * API, the text stays as it is and ranges are painted over it (no new
 * elements; colours and decorations, not italic or bold); otherwise its
 * HTML is replaced.
 */
export function highlightElement(element, options = {}) {
  const language = options.language ?? languageOf(element);
  const theme = options.theme ?? DEFAULTS.theme;
  const code = element.textContent;
  if (options.mode === "ranges" && globalThis.CSS?.highlights && globalThis.Highlight) {
    const r = wasm.ranges(code, language, theme);
    element.textContent = code;
    const text = element.firstChild;
    const [color, background] = wasm.colors(theme);
    element.style.color = color;
    element.style.backgroundColor = background;
    addRules(r.css);
    const { offsets, names } = r;
    for (let i = 0; i + 2 < offsets.length && text; i += 3) {
      const range = new Range();
      range.setStart(text, offsets[i]);
      range.setEnd(text, offsets[i + 1]);
      const name = names[offsets[i + 2]];
      let h = CSS.highlights.get(name);
      if (!h) {
        h = new Highlight();
        CSS.highlights.set(name, h);
      }
      h.add(range);
    }
    r.free();
    return;
  }
  element.innerHTML = highlight(code, language, {
    format: "inline",
    ...options,
    theme,
    pre: false,
  });
}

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
  lineHtml(i, { format = "classes", theme = DEFAULTS.theme, brackets = false } = {}) {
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
  lineRanges(i, theme = DEFAULTS.theme) {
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

/** Highlights every element `selector` finds (code blocks of Markdown's HTML, by default). */
export function highlightAll(selector = 'pre code[class*="language-"]', options = {}) {
  for (const element of document.querySelectorAll(selector)) {
    highlightElement(element, options);
  }
}

function languageOf(element) {
  for (const e of [element, element.parentElement]) {
    for (const c of e?.classList ?? []) {
      if (c.startsWith("language-")) return c.slice("language-".length);
    }
  }
  return "plaintext";
}

const rules = new Set();
let sheet;

function addRules(css) {
  sheet ??= document.head.appendChild(document.createElement("style")).sheet;
  for (const rule of css.split("\n")) {
    if (rule && !rules.has(rule)) {
      rules.add(rule);
      sheet.insertRule(rule, sheet.cssRules.length);
    }
  }
}
