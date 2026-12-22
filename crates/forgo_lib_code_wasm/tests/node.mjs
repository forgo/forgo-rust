// The built package (pkg/, from scripts/build.sh) in Node: documents
// edited as VS Code edits, over the same WebAssembly as the highlighting.
//
//   node tests/node.mjs
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const pkg = new URL("../pkg/", import.meta.url);
const hl = await import(new URL("index.js", pkg));
hl.loadSync(await readFile(new URL("code_bg.wasm", pkg)));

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

await check("the highlighting comes along", () => {
  const html = hl.highlight("[1, true]", "json", { format: "classes", pre: false });
  assert.match(html, /hl-constant\.language\.json/);
  assert.ok(hl.languages().includes("rust"));
});

await check("a language loaded on demand edits as VS Code edits it", async () => {
  assert.equal(await hl.loadLanguage("python", { fetch: fetchFile }), "python");
  const e = new hl.Engine("def f():", "python");
  e.selections = [{ anchor: { line: 0, column: 8 }, head: { line: 0, column: 8 } }];
  e.command("type", { text: "\n" });
  e.command("type", { text: "(" });
  assert.equal(e.text, "def f():\n    ()");
  assert.deepEqual(e.selections[0].head, { line: 1, column: 5 });
  e.free();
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
  assert.deepEqual(doc.lineTokens(2), [{ t: "comment", v: "[2]" }]);
  const r = doc.lineRanges(2);
  assert.equal(r.offsets.length % 3, 0);
  assert.ok(r.css.includes("::highlight(hl-"));
  assert.throws(() => doc.line(9), /no line 9/);
  assert.throws(() => doc.edit({ line: 0, column: 99 }, { line: 0, column: 99 }, "x"), /past line 0/);
  assert.equal(doc.text, '/*{"a": "éx", "b": 1}\n// c\n[2]');
  doc.free();
});

await check("an engine run by VS Code's command IDs, at every cursor", async () => {
  await hl.loadLanguage("javascript", { fetch: fetchFile });
  const e = new hl.Engine("let é = 1;\nuse(é);", "javascript", { tabSize: 2, indentSize: 2 });
  e.selections = [{ anchor: { line: 0, column: 4 }, head: { line: 0, column: 4 } }];
  e.command("editor.action.addSelectionToNextFindMatch");
  e.command("editor.action.addSelectionToNextFindMatch");
  assert.equal(e.selections.length, 2);
  assert.equal(e.command("type", { text: "😀" }), true);
  assert.equal(e.text, "let 😀 = 1;\nuse(😀);");
  assert.deepEqual(e.selections[1].head, { line: 1, column: 6 });
  // The edits, for a view that moves what it shows.
  let lines = ["let é = 1;", "use(é);"];
  for (const { from, to, text } of e.takeEdits()) {
    const put = lines[from.line].slice(0, from.column) + text + lines[to.line].slice(to.column);
    lines.splice(from.line, to.line - from.line + 1, ...put.split("\n"));
  }
  assert.equal(lines.join("\n"), e.text);
  assert.deepEqual(e.takeEdits(), []);
  e.command("undo");
  assert.equal(e.text, "let é = 1;\nuse(é);");
  assert.equal(e.selections.length, 2);
  // Copied, and pasted a piece at each cursor.
  const copied = e.copy();
  assert.deepEqual(copied, { text: "é\né", pasteOnNewLine: false, multicursorText: ["é", "é"] });
  e.command("cursorRight");
  e.command("paste", copied);
  assert.equal(e.text, "let éé = 1;\nuse(éé);");
  // The mouse's commands, and moving over lines folded away.
  e.command("_moveTo", { position: { line: 0, column: 0 } });
  e.command("createCursor", { position: { line: 1, column: 0 } });
  assert.equal(e.selections.length, 2);
  e.command("_wordSelect", { position: { line: 1, column: 1 } });
  assert.deepEqual(e.selections, [{ anchor: { line: 1, column: 0 }, head: { line: 1, column: 3 } }]);
  e.command("paste", { text: "a\nb\nc" });
  e.setHiddenLines([{ start: 1, end: 2 }]);
  e.command("cursorUp");
  assert.equal(e.selections[0].head.line, 0);
  e.setHiddenLines([]);
  e.command("undo");
  // Places past the end, and the language's own rules.
  e.selections = [{ anchor: { line: 9, column: 0 }, head: { line: Infinity, column: Infinity } }];
  e.command("type", { text: "{" });
  e.command("type", { text: "\n" });
  assert.equal(e.text, "let éé = 1;\nuse(éé);{\n  \n}");
  e.highlight();
  assert.ok(e.lineHtml(0).includes("hl-"));
  assert.deepEqual(e.matchingBracket({ line: 3, column: 1 })[0], { line: 1, column: 8, length: 1 });
  assert.throws(() => e.command("nope"), /no command "nope"/);
  assert.throws(() => e.command("type"), /type: no text/);
  assert.throws(() => e.setOptions({ tabSize: "wide" }), /tabSize/);
  const pieces = e.lineTokens(0);
  assert.equal(pieces.map((p) => p.v).join(""), e.line(0));
  assert.deepEqual(pieces[0], { t: "keyword", v: "let" });
  // The same line exactly as a VS Code theme has it, and back.
  e.theme = "one-dark-pro";
  const styled = e.lineTokens(1);
  assert.equal(styled.map((p) => p.v).join(""), e.line(1));
  assert.deepEqual(styled[0], { t: "text", v: "use", s: "color:#61afef" });
  assert.match(styled[1].s, /^color:#/);
  assert.equal(e.themeColors.background, "#282c34");
  assert.throws(() => (e.theme = "nope"), /nope/);
  assert.equal(e.theme, null);
  assert.equal(e.themeColors, null);
  assert.deepEqual(e.lineTokens(0), pieces);
  e.setLanguage("json");
  assert.ok(e.lineHtml(0).includes(".json"), e.lineHtml(0));
  e.free();
});

if (failures > 0) {
  console.log(`${failures} failed`);
  process.exit(1);
}
