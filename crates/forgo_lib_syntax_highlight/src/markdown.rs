//! Markdown's code blocks, highlighted: [`html::Options`] is a
//! [`forgo_lib_markdown::Highlighter`] (feature `markdown`).

use crate::{Highlighter, Language, html};
use forgo_lib_markdown::CodeBlock;

/// Writes Markdown's code blocks highlighted, as these options say: each
/// block's language (the first word of its info string) found by
/// [`Language::find`]. A block in a language this build doesn't have, or
/// in none, is left to Markdown: `<pre><code>` and its text.
///
/// The `<code>` keeps the `language-…` class Markdown gives it.
///
/// ```
/// use forgo_lib_markdown::{Document, HtmlOptions};
/// use forgo_lib_syntax_highlight::{Theme, html};
///
/// let doc = Document::parse("```rust\nlet x = 1;\n```\n\n```cobol\nDISPLAY.\n```\n");
/// let code = html::Options::inline(Theme::github_dark_default());
/// let out = doc.to_html_with(&HtmlOptions::default().with_highlighter(&code));
/// assert!(out.starts_with(
///     "<pre class=\"hl\" style=\"color:#e6edf3;background-color:#0d1117\">\
///      <code class=\"language-rust\"><span style=\"color:#ff7b72\">let</span>"
/// ));
/// // No COBOL here: Markdown writes it.
/// assert!(out.ends_with("<pre><code class=\"language-cobol\">DISPLAY.\n</code></pre>\n"));
/// ```
impl forgo_lib_markdown::Highlighter for html::Options<'_> {
    fn highlight(&self, code: &CodeBlock<'_>, out: &mut String) -> bool {
        let name = code.language();
        if name.is_empty() {
            return false;
        }
        let Some(language) = Language::find(name) else {
            return false;
        };
        let html = Highlighter::new(language).to_html(code.text(), &self.with_pre(true));
        // `<pre ...><code>`: the class goes on the code.
        match html.find("<code>") {
            Some(at) => {
                out.push_str(&html[..at]);
                out.push_str("<code class=\"language-");
                for c in name.chars() {
                    match c {
                        '&' => out.push_str("&amp;"),
                        '<' => out.push_str("&lt;"),
                        '>' => out.push_str("&gt;"),
                        '"' => out.push_str("&quot;"),
                        c => out.push(c),
                    }
                }
                out.push_str("\">");
                out.push_str(&html[at + "<code>".len()..]);
            }
            None => out.push_str(&html),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::html;
    use forgo_lib_markdown::{Document, HtmlOptions};

    fn render(md: &str, code: &html::Options<'_>) -> String {
        Document::parse(md).to_html_with(&HtmlOptions::default().with_highlighter(code))
    }

    #[test]
    fn code_blocks() {
        let classes = html::Options::scopes();
        assert_eq!(
            render("```json\n[1]\n```\n", &classes),
            "<pre class=\"hl\"><code class=\"language-json\"><span class=\"hl-source.json\">\
             <span class=\"hl-meta.structure.array.json\">\
             <span class=\"hl-punctuation.definition.array.begin.json\">[</span>\
             <span class=\"hl-constant.numeric.json\">1</span>\
             <span class=\"hl-punctuation.definition.array.end.json\">]</span></span>\n</span>\
             </code></pre>\n"
        );
        // By alias and extension, as code blocks name them.
        assert!(render("```rs\nfn\n```\n", &classes).contains("hl-keyword.other.fn.rust"));
        // Indented blocks have no language; unknown ones keep Markdown's.
        assert_eq!(render("    x\n", &classes), "<pre><code>x\n</code></pre>\n");
        assert_eq!(
            render("```nope\nx\n```\n", &classes),
            "<pre><code class=\"language-nope\">x\n</code></pre>\n"
        );
        // The rest of the info string doesn't matter.
        assert!(render("```json title=\"a\"\n1\n```\n", &classes).contains("language-json\">"));
    }

    #[test]
    fn options_decide_the_form() {
        let short = render(
            "```rust\nfn\n```\n",
            &html::Options::short().with_lines(true),
        );
        assert!(short.contains("<span class=\"line\">"), "{short}");
        assert!(short.contains("<span class=\"k\">fn</span>"), "{short}");
        // Without `<pre>` asked for, still a block.
        let bare = render(
            "```rust\nfn\n```\n",
            &html::Options::scopes().with_pre(false),
        );
        assert!(bare.starts_with("<pre class=\"hl\"><code class=\"language-rust\">"));
    }
}
