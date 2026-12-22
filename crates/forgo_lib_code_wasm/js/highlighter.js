// Code shown, not edited, as nodes: for forgo-ui's <forgo-code>, or any
// element. Nothing is parsed as HTML.

import { Document } from "./document.js";
import { colors } from "./highlighting.js";

/**
 * A function from a text and its language to nodes making up the text, a
 * `<span class="tok tok-<role>">` for each piece with a role
 * (`<forgo-code>`'s own classes), or with a built-in VS Code `theme`, a span
 * in its exact style. The function's `colors` are the theme's `{ foreground,
 * background }`, or null. The language is one built in, or loaded before
 * (`loadLanguage`).
 *
 *   codeElement.highlighter = highlighter({ theme: "one-dark-pro" });
 */
export function highlighter({ theme = null } = {}) {
  const highlight = (text, language) => {
    const doc = new Document(text, language);
    try {
      doc.theme = theme;
      const nodes = [];
      for (let i = 0; i < doc.lineCount; i++) {
        if (i > 0) nodes.push(document.createTextNode("\n"));
        for (const { t, v, s } of doc.lineTokens(i)) {
          if (t === "text" && !s) {
            nodes.push(document.createTextNode(v));
            continue;
          }
          const span = document.createElement("span");
          if (s) span.style.cssText = s;
          else span.className = `tok tok-${t}`;
          span.textContent = v;
          nodes.push(span);
        }
      }
      return nodes;
    } finally {
      doc.free();
    }
  };
  const [foreground, background] = theme ? colors(theme) : [];
  highlight.colors = theme ? { foreground, background } : null;
  return highlight;
}
