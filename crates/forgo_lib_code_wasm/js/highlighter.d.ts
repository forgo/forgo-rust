/**
 * A function from a text and its language to nodes making up the text:
 * `<forgo-code>`'s `highlighter`. Spans have a class for their role
 * (`tok tok-keyword`), or with a built-in VS Code `theme`, its exact style.
 */
export function highlighter(options?: { theme?: string | null }): Highlighter;

export interface Highlighter {
  (text: string, language: string): Node[];
  /** The theme's own colours, or null without one. */
  readonly colors: { foreground: string; background: string } | null;
}
