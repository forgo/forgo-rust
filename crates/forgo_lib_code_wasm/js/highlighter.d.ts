/**
 * A function from a text and its language to nodes making up the text:
 * `<forgo-code>`'s `highlighter`. Spans have a class for their role
 * (`tok tok-keyword`), or with a built-in VS Code `theme`, its exact style.
 */
export function highlighter(options?: { theme?: string | null }): (text: string, language: string) => Node[];
