// Types for editor.js.

import type { Document, Place } from "./index.js";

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
  /** Pin the first lines of the blocks around the top line, as VS Code's sticky scroll (on by default). */
  stickyScroll?: boolean;
}

/** A selection: where it started (anchor) and where the caret is (head). */
export interface Selection {
  anchor: Place;
  head: Place;
}

/**
 * An editor over a text, filling `parent`: only the lines on screen are in
 * the page; a caret and a selection, moved by keyboard and mouse; typing,
 * IME, cut, copy, paste, undo and redo. It fires `selectionchange` and
 * `change` (`{ from, to, text }`) on its element.
 */
export class Editor {
  constructor(parent: Element, options?: EditorOptions);
  readonly document: Document;
  readonly text: string;
  readonly element: HTMLElement;
  readonly lineHeight: number;
  /** The lines in the page now (last not included). */
  readonly rendered: { first: number; last: number };
  readonly selection: Selection;
  readonly selectedText: string;
  /** A built-in theme's name; set it to recolour. */
  theme: string;
  /** The language; set it (its grammar added) to highlight the text as another. */
  language: string;
  readOnly: boolean;
  /** The ranges of lines that fold (VS Code's indentation and markers), the start shown. */
  readonly foldingRanges: { start: number; end: number }[];
  /** The first lines of the ranges folded. */
  readonly folded: number[];
  /** The document's outline (see `Document.symbols`); sticky scroll pins these when there are any. */
  readonly symbols: import("./index.js").Symbol[];
  /** The lines pinned at the top now (sticky scroll). */
  readonly stickyLines: number[];
  /** Folds the range starting at `line` (or the innermost around it); the caret's line by default. */
  fold(line?: number): boolean;
  /** Unfolds the range starting at `line`, and those around it. */
  unfold(line?: number): boolean;
  foldAll(): void;
  unfoldAll(): void;
  /** Replaces the selection with `text`. */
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
