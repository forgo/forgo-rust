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
export function addGrammar(grammar: string | object, names?: string[]): string;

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
