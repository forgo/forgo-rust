import type { Ranges } from "./highlighting";

/** A place in a document: a line and a column, from 0, the column in UTF-16 code units. */
export interface Place {
  line: number;
  column: number;
}

/** A symbol in a document's outline. */
export interface Symbol {
  name: string;
  kind: "function" | "class" | "interface" | "struct" | "enum" | "trait" | "type" | "module" | "section";
  line: number;
  column: number;
  /** The last line it spans. */
  end: number;
  /** How many symbols it's inside. */
  depth: number;
}

/** What a keystroke did: its edit (places as the text was), and the selection after it. */
export interface Keystroke {
  from: Place;
  to: Place;
  text: string;
  removed: string;
  anchor: Place;
  head: Place;
  /** Where a closing character the editor put in is. */
  closed: Place | null;
}

/** A text being edited, kept highlighted as it changes. */
export class Document {
  constructor(code: string, language: string);
  readonly lineCount: number;
  readonly text: string;
  line(i: number): string;
  edit(from: Place, to: Place, text: string): void;
  highlight(lines?: number): boolean;
  changed(): { start: number; end: number } | null;
  lineHtml(i: number, options?: { format?: "classes" | "short" | "inline"; theme?: string; brackets?: boolean }): string;
  foldingRanges(tabSize?: number): { start: number; end: number }[];
  symbols(tabSize?: number): Symbol[];
  matchingBracket(place: Place): [{ line: number; column: number; length: number }, { line: number; column: number; length: number }] | null;
  lineRanges(i: number, theme?: string): Ranges;
  typing(anchor: Place, head: Place, text: string, closed?: Place[]): Keystroke;
  enter(anchor: Place, head: Place, indent?: string): Keystroke;
  backspace(anchor: Place, head: Place, closed?: Place[], indent?: number): Keystroke;
  toggleLineComment(anchor: Place, head: Place): Keystroke | null;
  free(): void;
}
