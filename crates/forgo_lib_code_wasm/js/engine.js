// forgo_lib_code's Editor in the browser: many cursors, undo, and VS Code's
// commands by their IDs. It draws nothing: an editor in the page asks it
// what to show. Load the WebAssembly first (`load`, from index.js).

import * as wasm from "./code.js";
import { View } from "./view.js";

/**
 * An editor's core. Places are `{ line, column }`, from 0, columns in
 * UTF-16 code units. After a command, `takeEdits()` says what it did to the
 * text, `changed()` which lines to paint again, and `selections` where the
 * cursors are. Call `free()` when done with it.
 */
export class Engine extends View {
  #engine;

  /** An editor of `text` in `language`, with VS Code's settings in `options`. */
  constructor(text, language, options) {
    const engine = new wasm.Engine(text, language);
    super(engine);
    this.#engine = engine;
    if (options) this.setOptions(options);
  }

  /** Runs the command VS Code runs by `id`: whether the text changed. */
  command(id, args) {
    return this.#engine.command(id, args === undefined ? "" : JSON.stringify(args));
  }

  /** The selections, `[{ anchor, head }]`, the primary first. */
  get selections() {
    const v = this.#engine.selections();
    const out = [];
    for (let i = 0; i < v.length; i += 4) {
      out.push({ anchor: { line: v[i], column: v[i + 1] }, head: { line: v[i + 2], column: v[i + 3] } });
    }
    return out;
  }

  /** Those that touch become one; places past an end go to it. */
  set selections(all) {
    const flat = all.flatMap(({ anchor, head }) => [anchor.line, anchor.column, head.line, head.column]);
    this.#engine.setSelections(Uint32Array.from(flat, (n) => Math.max(0, Math.min(n, 0xffffffff))));
  }

  /**
   * Says which lines a view has folded away, `[{ start, end }]` (both
   * hidden): moving up and down passes over them. Say it again after an
   * edit that moves them.
   */
  setHiddenLines(ranges) {
    this.#engine.setHidden(Uint32Array.from(ranges.flatMap((r) => [r.start, r.end])));
  }

  /** Sets the settings given, by VS Code's names; the others stay. */
  setOptions(options) {
    this.#engine.setOptions(JSON.stringify(options));
  }

  /** Edits the text as another language: the selections and what can be undone stay. */
  setLanguage(language) {
    this.#engine.setLanguage(language);
  }

  /** What copying takes, as `paste` has it back: `{ text, pasteOnNewLine, multicursorText }`. */
  copy() {
    const [text, whole, ...pieces] = this.#engine.copy();
    return { text, pasteOnNewLine: whole !== "", multicursorText: pieces.length > 0 ? pieces : null };
  }

  /** An edit from outside the commands, the cursors carried through it. */
  replace(from, to, text) {
    this.#engine.replace(from.line, from.column, to.line, to.column, text);
  }

  /** The edits made since last asked, `[{ from, to, text }]`, in order, each in the text as it was just before. */
  takeEdits() {
    const edits = this.#engine.takeEdits();
    const { places: p, texts } = edits;
    edits.free();
    return texts.map((text, i) => ({
      from: { line: p[4 * i], column: p[4 * i + 1] },
      to: { line: p[4 * i + 2], column: p[4 * i + 3] },
      text,
    }));
  }
}
