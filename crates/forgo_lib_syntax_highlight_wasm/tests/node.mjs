// The built package (pkg/, from scripts/build.sh) in Node: the wrapper
// over the WebAssembly, grammars loaded on demand.
//
//   node tests/node.mjs
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const pkg = new URL("../pkg/", import.meta.url);
const hl = await import(new URL("index.js", pkg));
hl.loadSync(await readFile(new URL("highlight_bg.wasm", pkg)));

// Node can't fetch files: read them.
const fetchFile = async (url) => {
  try {
    return new Response(await readFile(fileURLToPath(url)));
  } catch {
    return new Response(null, { status: 404 });
  }
};

let failures = 0;
async function check(name, f) {
  try {
    await f();
    console.log(`ok   ${name}`);
  } catch (e) {
    failures++;
    console.log(`FAIL ${name}\n${e.stack ?? e}`);
  }
}

await check("highlights Rust with inline styles", () => {
  const html = hl.highlight("fn main() {}", "rust", { pre: false });
  assert.match(html, /^<span style="color:#ff7b72">fn<\/span>/);
});

await check("scope classes and their stylesheet", () => {
  const html = hl.highlight("[1, true]", "json", { format: "classes" });
  assert.ok(html.startsWith('<pre class="hl"><code>'));
  assert.ok(html.includes('<span class="hl-constant.language.json">true</span>'));
  assert.ok(hl.stylesheet("github-light-default").startsWith(".hl{color:#1f2328"));
});

await check("ANSI", () => {
  assert.ok(hl.highlight("true", "json", { format: "ansi" }).includes("\x1b[38;2;"));
});

await check("errors are Errors", () => {
  assert.throws(() => hl.highlight("x", "cobol"), /no language named "cobol"/);
  assert.throws(() => hl.highlight("x", "rust", { theme: "nope" }), /no built-in theme/);
});

await check("lists", () => {
  assert.ok(hl.languages().includes("rust"));
  assert.deepEqual(hl.themes().length, 7);
});

await check("a language loaded on demand, with what it includes", async () => {
  assert.equal(await hl.loadLanguage("py", { fetch: fetchFile }), "python");
  const html = hl.highlight("def f(): pass", "python", { format: "classes", pre: false });
  assert.ok(html.includes('<span class="hl-storage.type.function.python">def</span>'), html);
  // HTML embeds CSS and JavaScript: all three load.
  assert.equal(await hl.loadLanguage("html", { fetch: fetchFile }), "html");
  const page = hl.highlight("<style>a { color: red }</style>", "html", { format: "classes" });
  assert.ok(page.includes("hl-support.type.property-name.css"), page);
  assert.equal(await hl.loadLanguage("no-such-language", { fetch: fetchFile }), null);
});

await check("a grammar of one's own", () => {
  const scope = hl.addGrammar(
    { scopeName: "source.demo", patterns: [{ match: "\\bdemo\\b", name: "keyword.demo" }] },
    ["demo"],
  );
  assert.equal(scope, "source.demo");
  assert.ok(hl.highlight("a demo", "demo", { format: "classes" }).includes("hl-keyword.demo"));
});

await check("a language loaded on demand edits as VS Code edits it", async () => {
  assert.equal(await hl.loadLanguage("python", { fetch: fetchFile }), "python");
  const doc = new hl.Document("def f():", "python");
  const k = doc.enter({ line: 0, column: 8 }, { line: 0, column: 8 }, "    ");
  assert.equal(k.text, "\n    ");
  assert.deepEqual(k.head, { line: 1, column: 4 });
  const t = doc.typing({ line: 1, column: 4 }, { line: 1, column: 4 }, "(");
  assert.equal(t.text, "()");
  doc.free();
});

await check("a document kept highlighted as it's edited", () => {
  const doc = new hl.Document('{"a": "é", "b": 1}\n// c\n[2]', "jsonc");
  assert.equal(doc.lineCount, 3);
  assert.ok(doc.lineHtml(2).includes('<span class="hl-constant.numeric.json.comments">2</span>'));
  assert.deepEqual(doc.changed(), { start: 0, end: 3 });
  // Typing inside the string (after `{"a": "é`, 8 UTF-16 code units).
  doc.edit({ line: 0, column: 8 }, { line: 0, column: 8 }, "x");
  assert.equal(doc.line(0), '{"a": "éx", "b": 1}');
  assert.equal(doc.highlight(), true);
  assert.deepEqual(doc.changed(), { start: 0, end: 1 });
  // A comment opened on the first line: the lines after it change.
  doc.edit({ line: 0, column: 0 }, { line: 0, column: 0 }, "/*");
  doc.highlight();
  assert.deepEqual(doc.changed(), { start: 0, end: 3 });
  assert.ok(doc.lineHtml(2).includes("hl-comment.block"), doc.lineHtml(2));
  assert.ok(doc.lineHtml(2, { format: "inline" }).includes('style="color:#'));
  const r = doc.lineRanges(2);
  assert.equal(r.offsets.length % 3, 0);
  assert.ok(r.css.includes("::highlight(hl-"));
  assert.throws(() => doc.line(9), /no line 9/);
  assert.throws(() => doc.edit({ line: 0, column: 99 }, { line: 0, column: 99 }, "x"), /past line 0/);
  assert.equal(doc.text, '/*{"a": "éx", "b": 1}\n// c\n[2]');
  doc.free();
});

if (failures > 0) {
  console.log(`${failures} failed`);
  process.exit(1);
}
