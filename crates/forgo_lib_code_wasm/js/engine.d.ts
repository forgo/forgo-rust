import type { Place } from "./view";
import { View } from "./view";

/** A selection: a caret when its ends are the same place. */
export interface Selection {
  anchor: Place;
  /** Where its caret is. */
  head: Place;
}

/** What copying takes, and `paste` puts back. */
export interface Copied {
  text: string;
  /** Whether it's a caret's whole line, to paste above the line. */
  pasteOnNewLine: boolean;
  /** Each cursor's piece, when there are several. */
  multicursorText: string[] | null;
}

type AutoClosing = "always" | "languageDefined" | "beforeWhitespace" | "never";
type AutoClosed = "always" | "auto" | "never";

/** VS Code's settings, by its names, with its defaults. */
export interface Options {
  tabSize?: number;
  indentSize?: number;
  insertSpaces?: boolean;
  wordSeparators?: string;
  useTabStops?: boolean;
  /** How many lines Page Up and Page Down move. */
  pageSize?: number;
  trimAutoWhitespace?: boolean;
  findMatchCase?: boolean;
  findWholeWord?: boolean;
  autoIndent?: "none" | "keep" | "brackets" | "advanced" | "full";
  autoClosingBrackets?: AutoClosing;
  autoClosingQuotes?: AutoClosing;
  autoClosingComments?: AutoClosing;
  autoClosingOvertype?: AutoClosed;
  autoClosingDelete?: AutoClosed;
  autoSurround?: "languageDefined" | "quotes" | "brackets" | "never";
  /** No command edits (`replace` still does). */
  readOnly?: boolean;
  "comments.insertSpace"?: boolean;
  "comments.ignoreEmptyLines"?: boolean;
}

/** The commands with arguments. */
export interface CommandArguments {
  type: { text: string };
  paste: { text: string; pasteOnNewLine?: boolean; multicursorText?: string[] | null };
  cursorMove: {
    to:
      | "left"
      | "right"
      | "up"
      | "down"
      | "prevBlankLine"
      | "nextBlankLine"
      | "wrappedLineStart"
      | "wrappedLineFirstNonWhitespaceCharacter"
      | "wrappedLineColumnCenter"
      | "wrappedLineEnd"
      | "wrappedLineLastNonWhitespaceCharacter"
      | "viewPortTop"
      | "viewPortCenter"
      | "viewPortBottom"
      | "viewPortIfOutside";
    by?: "character" | "halfLine" | "line" | "wrappedLine" | "foldedLine";
    value?: number;
    select?: boolean;
    /** The first and last lines on screen, for the viewport's moves. */
    visible?: { first: number; last: number };
  };
  /** What the mouse does. */
  _moveTo: { position: Place };
  _moveToSelect: { position: Place };
  createCursor: { position: Place; wholeLine?: boolean };
  _lastCursorMoveToSelect: { position: Place };
  _wordSelect: { position: Place };
  _wordSelectDrag: { position: Place };
  lastCursorWordSelect: { position: Place };
  _lineSelect: { position: Place };
  _lineSelectDrag: { position: Place };
  lastCursorLineSelect: { position: Place };
  lastCursorLineSelectDrag: { position: Place };
  /** A column selection to `line` and a visible column (a tab counted as wide as it shows). */
  columnSelect: { line: number; column: number; extend?: boolean };
}

/** An edit made: places in the text as it was just before. */
export interface Edited {
  from: Place;
  to: Place;
  text: string;
}

/** An editor's core: many cursors, undo, and VS Code's commands by their IDs. */
export class Engine extends View {
  constructor(text: string, language: string, options?: Options);
  /** Runs a command by VS Code's ID (`editor.action.commentLine`, `cursorWordLeft`, `undo`, …): whether the text changed. */
  command<Id extends keyof CommandArguments>(id: Id, args: CommandArguments[Id]): boolean;
  command(id: "deleteInsideWord", args?: { onlyWord?: boolean }): boolean;
  command(id: "editor.action.trimTrailingWhitespace", args?: { reason?: string }): boolean;
  command(id: string): boolean;
  /** The primary first. */
  selections: Selection[];
  /** The lines a view has folded away (both ends hidden). */
  setHiddenLines(ranges: { start: number; end: number }[]): void;
  setOptions(options: Options): void;
  setLanguage(language: string): void;
  copy(): Copied;
  replace(from: Place, to: Place, text: string): void;
  takeEdits(): Edited[];
}
