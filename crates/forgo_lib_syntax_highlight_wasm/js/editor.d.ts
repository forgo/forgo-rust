// Types for editor.js.

import type { Document, Place } from "./index.js";

export interface EditorOptions {
  /** The text (empty by default). */
  text?: string;
  /** Its language: a name, alias or extension, or a grammar added under that name. */
  language?: string;
  /** A built-in theme (`themes()`). */
  theme?: string;
}

/** A selection: where it started (anchor) and where the caret is (head). */
export interface Selection {
  anchor: Place;
  head: Place;
}

/**
 * An editor over a text, filling `parent`: only the lines on screen are in
 * the page; a caret and a selection, moved by keyboard and mouse; copy.
 * Read-only for now. It fires `selectionchange` on its element.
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
  setSelection(anchor: Place, head?: Place): void;
  focus(): void;
  scrollToLine(line: number): void;
  destroy(): void;
}
