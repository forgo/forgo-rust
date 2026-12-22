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

/** What a piece of code is, coarsely. */
export type Role =
  | "text"
  | "keyword"
  | "fn"
  | "type"
  | "tag"
  | "attr"
  | "property"
  | "string"
  | "number"
  | "entity"
  | "comment"
  | "punct";

/** What a `Document` and an `Engine` both show of their text. */
export declare class View {
  readonly lineCount: number;
  readonly text: string;
  /** Line `i`, without its line break. */
  line(i: number): string;
  /** Highlights up to `lines` more lines (all by default): whether all are. */
  highlight(lines?: number): boolean;
  /** The lines whose highlighting changed since last asked (`end` not included), or null. */
  changed(): { start: number; end: number } | null;
  lineHtml(i: number, options?: { format?: "classes" | "short" | "inline"; theme?: string; brackets?: boolean }): string;
  /** A built-in VS Code theme for `lineTokens`, or null to colour by role. */
  theme: string | null;
  /** The theme's colours by VS Code's names, with `foreground` and `background`; null without a theme. */
  readonly themeColors: Record<string, string> | null;
  /** The line in pieces, each with its role, or with a `theme`, its style (`s`: CSS declarations). */
  lineTokens(i: number): { t: Role; v: string; s?: string }[];
  foldingRanges(tabSize?: number): { start: number; end: number }[];
  symbols(tabSize?: number): Symbol[];
  matchingBracket(place: Place): [{ line: number; column: number; length: number }, { line: number; column: number; length: number }] | null;
  lineRanges(i: number, theme?: string): Ranges;
  /** Lets go of its memory in the WebAssembly. */
  free(): void;
}
