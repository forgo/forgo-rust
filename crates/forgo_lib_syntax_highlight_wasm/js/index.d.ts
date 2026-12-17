// Types for index.js.

/** What the WebAssembly can be loaded from. */
export type Source = string | URL | Request | Response | BufferSource | WebAssembly.Module;

export function load(source?: Source): Promise<unknown>;
export function loadSync(bytes: BufferSource | WebAssembly.Module): void;

export interface HighlightOptions {
  /** A built-in theme (`themes()`), for inline styles and ANSI. */
  theme?: string;
  /** `inline` (the default), `classes`, `short` or `ansi`. */
  format?: "inline" | "classes" | "short" | "ansi";
  /** Wrap the HTML in `<pre><code>` (the default). */
  pre?: boolean;
  /** Wrap each line in `<span class="line">`. */
  lines?: boolean;
}

export function highlight(code: string, language: string, options?: HighlightOptions): string;

export function stylesheet(
  theme?: string,
  options?: { format?: "classes" | "short"; selector?: string },
): string;

export function languages(): string[];
export function themes(): string[];
export function colors(theme?: string): [string, string];
export function editorColors(theme?: string): Record<string, string>;
export function addGrammar(grammar: string | object, names?: string[]): string;
export function addConfiguration(name: string, configuration: string | object): void;

export interface LoadOptions {
  /** Where the grammars are: the package's grammars/ by default. */
  base?: string | URL;
  /** The fetch to use (Node can't fetch files: pass one that reads them). */
  fetch?: (url: URL) => Promise<Response>;
}

export function loadGrammar(scope: string, options?: LoadOptions & { names?: string[] }): Promise<string>;
export function loadLanguage(name: string, options?: LoadOptions): Promise<string | null>;

export interface ElementOptions extends HighlightOptions {
  language?: string;
  /** `html` (the default) or `ranges` (the CSS Custom Highlight API). */
  mode?: "html" | "ranges";
}

export function highlightElement(element: Element, options?: ElementOptions): void;
export function highlightAll(selector?: string, options?: ElementOptions): void;

/** A place in a document: a line and a column, from 0, the column in UTF-16 code units. */
export interface Place {
  line: number;
  column: number;
}

/** Ranges for the CSS Custom Highlight API. */
export interface Ranges {
  /** Each range as its start, end (UTF-16 code units) and style's index in `names`. */
  offsets: Uint32Array;
  /** The highlight names, one per style. */
  names: string[];
  /** A `::highlight()` rule for each name. */
  css: string;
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
