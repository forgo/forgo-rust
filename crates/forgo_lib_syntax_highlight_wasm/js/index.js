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
