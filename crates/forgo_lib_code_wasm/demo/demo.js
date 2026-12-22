// The demo: the editor, the languages and themes, samples and files, and
// what each edit costs.

import * as hl from "../pkg/index.js";
import { Editor } from "../pkg/editor.js";
import { SAMPLES, large } from "./samples.js";

const $ = (id) => document.getElementById(id);

const THEMES = {
  "github-dark-default": "GitHub Dark",
  "github-light-default": "GitHub Light",
  "github-dark-high-contrast": "GitHub Dark High Contrast",
  "github-light-high-contrast": "GitHub Light High Contrast",
  "one-dark-pro": "One Dark Pro",
  "solarized-dark": "Solarized Dark",
  "solarized-light": "Solarized Light",
};

await hl.load();
const manifest = await (await fetch(new URL("../pkg/grammars/languages.json", import.meta.url))).json();
const named = new Map(manifest.map((l) => [l.id, l.aliases[0] ?? l.id]));

/** Makes `id` ready to highlight: compiled in, or its grammar fetched. */
async function ready(id) {
  if (!hl.languages().includes(id)) await hl.loadLanguage(id);
  return id;
}

function option(select, value, text) {
  const o = document.createElement("option");
  o.value = value;
  o.textContent = text;
  select.appendChild(o);
}

const languages = $("language");
for (const l of [...manifest].sort((a, b) => named.get(a.id).localeCompare(named.get(b.id)))) {
  option(languages, l.id, named.get(l.id));
}
const themes = $("theme");
for (const t of hl.themes()) option(themes, t, THEMES[t] ?? t);
const samples = $("sample");
SAMPLES.forEach((s, i) => option(samples, String(i), s.name));
option(samples, "large", "20,000 lines (Rust)");

const first = SAMPLES[0];
const editor = new Editor($("editor"), { text: first.text, language: await ready(first.language) });
languages.value = first.language;

/** The page takes the theme's colours. */
function paint(theme) {
  editor.theme = theme;
  const [fg, bg] = hl.colors(theme);
  const root = document.documentElement.style;
  root.setProperty("--fg", fg);
  root.setProperty("--bg", bg);
  document.documentElement.classList.toggle("light", theme.includes("light"));
}
themes.value = matchMedia("(prefers-color-scheme: light)").matches ? "github-light-default" : "github-dark-default";
paint(themes.value);

languages.addEventListener("change", async () => {
  editor.language = await ready(languages.value);
  outline();
  editor.focus();
});
themes.addEventListener("change", () => {
  paint(themes.value);
  editor.focus();
});
samples.addEventListener("change", async () => {
  const sample = samples.value === "large" ? { text: large(), language: "rust" } : SAMPLES[Number(samples.value)];
  editor.language = await ready(sample.language);
  editor.setText(sample.text);
  editor.setSelection({ line: 0, column: 0 });
  languages.value = sample.language;
  editor.focus();
});

$("open").addEventListener("click", () => $("file").click());
$("file").addEventListener("change", async () => {
  const file = $("file").files[0];
  if (!file) return;
  const extension = file.name.includes(".") ? file.name.slice(file.name.lastIndexOf(".")).toLowerCase() : "";
  const found = manifest.find(
    (l) => l.filenames?.includes(file.name) || l.extensions.some((e) => e.toLowerCase() === extension),
  );
  const id = found?.id ?? "plaintext";
  editor.language = await ready(id);
  editor.setText(await file.text());
  editor.setSelection({ line: 0, column: 0 });
  if (found) languages.value = id;
  editor.focus();
});

// What an edit costs: from the key to the editor done with it (its
// document edited, highlighted again, and the lines on screen rendered).
let started = 0;
const input = editor.element.querySelector("textarea");
for (const kind of ["keydown", "beforeinput", "paste", "cut"]) {
  input.addEventListener(kind, () => (started ||= performance.now()), { capture: true });
}
editor.element.addEventListener("change", () => {
  if (!started) return;
  const at = started;
  queueMicrotask(() => {
    $("edit").textContent = `${(performance.now() - at).toFixed(1)} ms`;
  });
  started = 0;
});
input.addEventListener("keyup", () => (started = 0));

/** The outline: the document's functions, classes, types and headings; a click goes to one. */
function outline() {
  const list = $("outline");
  const symbols = editor.symbols;
  if (symbols.length === 0) {
    const empty = document.createElement("li");
    empty.className = "empty";
    empty.textContent = "No functions, types or headings found.";
    list.replaceChildren(empty);
    return;
  }
  list.replaceChildren(
    ...symbols.map((s) => {
      const item = document.createElement("li");
      const button = document.createElement("button");
      button.type = "button";
      button.style.paddingLeft = `${14 + s.depth * 14}px`;
      const kind = document.createElement("span");
      kind.className = "kind";
      kind.textContent = s.kind;
      const name = document.createElement("span");
      name.textContent = s.name;
      button.append(kind, name);
      button.addEventListener("click", () => {
        editor.setSelection({ line: s.line, column: s.column });
        editor.focus();
      });
      item.appendChild(button);
      return item;
    }),
  );
}
let outlineTimer = 0;
function outlineSoon() {
  clearTimeout(outlineTimer);
  outlineTimer = setTimeout(outline, 300);
}

function stats() {
  $("lines").textContent = editor.engine.lineCount.toLocaleString("en");
  $("progress").textContent = editor.engine.highlight(0) ? "All lines highlighted" : "Highlighting";
}
editor.element.addEventListener("change", stats);
editor.element.addEventListener("change", outlineSoon);
editor.element.addEventListener("selectionchange", (e) => {
  const { head, selections } = e.detail;
  $("place").textContent = `Line ${(head.line + 1).toLocaleString("en")}, column ${head.column + 1}${selections.length > 1 ? ` (${selections.length} cursors)` : ""}`;
});
setInterval(stats, 250);
stats();
outline();
editor.focus();

// `?test` (the browser test): the controls, used as a visitor would.
if (/[?&](test|post)\b/.test(location.search)) await test();

async function test() {
  const failures = [];
  const check = (name, ok) => ok || failures.push(name);
  const settle = () => new Promise((r) => setTimeout(r, 50));
  const highlighted = () => editor.element.querySelector(".hl-editor-line [class^='hl-']") !== null;
  try {
    check("the first sample is highlighted", highlighted());
  const names = [...$("outline").querySelectorAll("button")].map((b) => b.lastChild.textContent);
  check("its outline", names.join() === "word_counts,main");
  $("outline").querySelectorAll("button")[1].click();
  check("a symbol clicked goes to it", editor.selection.head.line === 17);
    samples.value = "1";
    samples.dispatchEvent(new Event("change"));
    for (let i = 0; i < 100 && editor.language !== "typescript"; i++) await settle();
    check("a sample in a language fetched on demand", editor.language === "typescript" && languages.value === "typescript");
    check("its lines are highlighted", editor.element.querySelector('.hl-editor-line [class*="hl-storage.type"]') !== null);
    // It edits by its configuration, fetched with it: `(` closed.
    const end = { line: editor.engine.lineCount - 1, column: 0 };
    editor.setSelection(end);
    editor.element.querySelector("textarea").dispatchEvent(
      new InputEvent("beforeinput", { inputType: "insertText", data: "(", bubbles: true, cancelable: true }),
    );
    check("pairs close in a language fetched on demand", editor.engine.line(end.line) === "()");
    editor.undo();
    themes.value = "solarized-light";
    themes.dispatchEvent(new Event("change"));
    check("the page takes the theme's colours", getComputedStyle(document.body).backgroundColor === "rgb(253, 246, 227)");
    samples.value = "large";
    samples.dispatchEvent(new Event("change"));
    for (let i = 0; i < 100 && editor.engine.lineCount < 20000; i++) await settle();
    stats();
    check("the large file", $("lines").textContent === "20,000");
    check("only a screen of it in the page", editor.element.querySelectorAll(".hl-editor-line").length < 120);
    languages.value = "ini";
    languages.dispatchEvent(new Event("change"));
    for (let i = 0; i < 100 && editor.language === "rust"; i++) await settle();
    check("another language for the same text", editor.language !== "rust" && editor.engine.lineCount === 20000);
    editor.undo();
    check("undo the large file", editor.engine.lineCount < 20000);
  } catch (e) {
    failures.push(`threw: ${e}`);
  }
  $("result").textContent = failures.length === 0 ? "ALL PASSED" : `FAILED: ${failures.join("; ")}`;
  if (location.search.includes("post")) fetch("/result", { method: "POST", body: $("result").textContent });
}
