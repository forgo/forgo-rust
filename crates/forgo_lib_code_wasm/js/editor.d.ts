// Types for editor.js.

import type { Edited, Engine, Options, Place, Selection } from "./index.js";

export { keymap, system } from "./keys.js";
export type { Bound, System } from "./keys.js";

export interface EditorOptions {
  /** The text (empty by default). */
  text?: string;
  /** Its language: a name, alias or extension, or a grammar added under that name. */
  language?: string;
  /** A built-in theme (`themes()`). */
  theme?: string;
  /** Not editable (false by default). */
  readOnly?: boolean;
  /** What Tab inserts, and lines indent by: four spaces by default, or "\t". */
  indent?: string;
  /** VS Code's settings, by its names. */
  options?: Options;
  /** Pin the first lines of the blocks around the top line, as VS Code's sticky scroll (on by default). */
  stickyScroll?: boolean;
}

/** `selectionchange`'s detail: the primary selection, and every one. */
export interface SelectionChange extends Selection {
  selections: Selection[];
}

/** `change`'s detail: the edits made, each in the text as it was just before. */
export interface Change {
  edits: Edited[];
}

/**
 * An editor over a text, filling `parent`: only the lines on screen are in
 * the page; every cursor and selection, by VS Code's keys and mouse;
 * typing, IME, cut, copy, paste, undo and redo. It fires `selectionchange`
 * (`SelectionChange`) and `change` (`Change`) on its element.
 */
export class Editor {
  constructor(parent: Element, options?: EditorOptions);
  /** The engine under it: its lines, highlighting and brackets. Edits and selections go through the editor. */
  readonly engine: Engine;
  readonly text: string;
  readonly element: HTMLElement;
  readonly lineHeight: number;
  /** The lines in the page now (last not included). */
  readonly rendered: { first: number; last: number };
  /** The primary selection. */
  readonly selection: Selection;
  /** Every selection, the primary first. */
  selections: Selection[];
  /** Each selection's text, a line break between. */
  readonly selectedText: string;
  /** VS Code's settings, by its names. */
  readonly options: Options;
  /** Sets the settings given; the others stay. */
  setOptions(options: Options): void;
  /** Runs a command by VS Code's ID: the engine's, and `editor.fold`, `editor.foldAll`, `scrollLineUp`, …: whether the text changed. */
  command(id: string, args?: object): boolean;
  /** A built-in theme's name; set it to recolour. */
  theme: string;
  /** The language; set it (its grammar added) to highlight the text as another. */
  language: string;
  /** Whether it can't be edited (`setText` still works). */
  readOnly: boolean;
  /** The ranges of lines that fold (VS Code's indentation and markers), the start shown. */
  readonly foldingRanges: { start: number; end: number }[];
  /** The first lines of the ranges folded. */
  readonly folded: number[];
  /** The document's outline (see `Engine.symbols`); sticky scroll pins these when there are any. */
  readonly symbols: import("./index.js").Symbol[];
  /** The lines pinned at the top now (sticky scroll). */
  readonly stickyLines: number[];
  /** Folds the range starting at `line` (or the innermost around it); the caret's line by default. */
  fold(line?: number): boolean;
  /** Unfolds the range starting at `line`, and those around it. */
  unfold(line?: number): boolean;
  foldAll(): void;
  unfoldAll(): void;
  /** Replaces every selection with `text`. */
  replaceSelection(text: string): void;
  /** Replaces the whole text (a step to undo). */
  setText(text: string): void;
  /** Undoes the last edit: whether there was one. */
  undo(): boolean;
  /** Does again the last edit undone: whether there was one. */
  redo(): boolean;
  setSelection(anchor: Place, head?: Place): void;
  focus(): void;
  scrollToLine(line: number): void;
  destroy(): void;
}
