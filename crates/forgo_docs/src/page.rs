//! One Markdown file as the HTML of a page's body.

use crate::Problem;
use crate::links::Links;
use crate::search::{Section, sections};
use crate::site::{Page, Workspace};
use forgo_lib_markdown::{
    Block, BlockKind, CodeBlock, Document, HtmlOptions, Inline, ParseOptions, Slugger, escape_html,
};
use forgo_lib_syntax_highlight::{Highlighter, Language, html};
use std::borrow::Cow;
use std::cell::RefCell;

/// A page's body, and what the page around it needs.
#[derive(Debug)]
pub struct Body {
    /// The first heading's text.
    pub title: Option<String>,
    /// The headings, in order.
    pub headings: Vec<Heading>,
    /// Its text by section, to search.
    pub sections: Vec<Section>,
    /// The HTML.
    pub html: String,
}

/// A heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// 1 to 6.
    pub level: u8,
    /// The id links to it use, as GitHub makes it.
    pub id: String,
    /// Its text, without markup.
    pub text: String,
}

/// Reads `text` as GitHub does.
pub fn parse(text: &str) -> Document {
    Document::parse_with(text, &ParseOptions::gfm())
}

/// The document's headings.
pub fn headings(doc: &Document) -> Vec<Heading> {
    fn walk(block: Block<'_>, slugger: &mut Slugger, out: &mut Vec<Heading>) {
        for child in block.children() {
            if let BlockKind::Heading { level, .. } = child.kind() {
                let text = child.plain_text();
                out.push(Heading {
                    level,
                    id: slugger.slug(&text),
                    text,
                });
            } else {
                walk(child, slugger, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(doc.root(), &mut Slugger::new(), &mut out);
    out
}

/// The first heading's text.
pub fn title(text: &str) -> Option<String> {
    headings(&parse(text)).into_iter().next().map(|h| h.text)
}

/// Makes the body of `page`, adding what is wrong in it to `problems`.
pub fn render(workspace: &Workspace, page: &Page, problems: &mut Vec<Problem>) -> Body {
    let text = match workspace.read(&page.source) {
        Ok(text) => text,
        Err(message) => {
            problems.push(Problem {
                file: page.source.clone(),
                line: 1,
                message,
            });
            String::new()
        }
    };
    let doc = parse(&text);
    let links = Links::new(workspace);
    let found = RefCell::new(Vec::new());
    let urls = |link: Inline<'_>, url: &str| match links.resolve(page, url) {
        Ok(href) => href,
        Err(message) => {
            found.borrow_mut().push(Problem {
                file: page.source.clone(),
                line: 1 + text[..link.span().start].matches('\n').count(),
                message,
            });
            None
        }
    };
    let html = doc.to_html_with(
        &HtmlOptions::default()
            .with_heading_ids(true)
            .with_highlighter(&code_block)
            .with_urls(&urls),
    );
    problems.append(&mut found.into_inner());
    let headings = headings(&doc);
    Body {
        title: headings.first().map(|h| h.text.clone()),
        html: decorate(&html, &headings),
        sections: sections(&doc, &headings),
        headings,
    }
}

/// Writes a code block highlighted, when it's in a language the build has.
fn code_block(code: &CodeBlock<'_>, out: &mut String) -> bool {
    let name = language(code.language());
    let text = shown_code(code.info(), code.text());
    out.push_str("<div class=\"code\">");
    match Language::find(name) {
        Some(language) => {
            let options = html::Options::scopes();
            out.push_str(&Highlighter::new(language).to_html(&text, &options));
        }
        None => {
            out.push_str("<pre class=\"hl\"><code>");
            escape_html(&text, out);
            out.push_str("</code></pre>");
        }
    }
    out.push_str("</div>\n");
    true
}

/// The part of code block `code` that is shown: all of it, but the lines
/// rustdoc hides.
pub fn shown_code<'c>(info: &str, code: &'c str) -> Cow<'c, str> {
    if language(info.split_whitespace().next().unwrap_or("")) == "rust" {
        without_hidden_lines(code)
    } else {
        code.into()
    }
}

/// A code block's language, of an info string's first word. rustdoc's
/// attributes (`rust,no_run`, or `no_run` alone) are Rust.
fn language(info: &str) -> &str {
    let first = info.split(',').next().unwrap_or("");
    match first {
        "no_run" | "ignore" | "should_panic" | "compile_fail" => "rust",
        // VS Code has no TOML of its own; INI's grammar is close.
        "toml" => "ini",
        first => first,
    }
}

/// Rust as rustdoc shows it: without the lines that start with `# `, which
/// only make the example compile (`##` writes a `#`).
fn without_hidden_lines(code: &str) -> Cow<'_, str> {
    if !code.lines().any(|l| l.trim_start().starts_with('#')) {
        return code.into();
    }
    let mut out = String::with_capacity(code.len());
    for line in code.split_inclusive('\n') {
        let text = line.trim_start();
        let bare = text.trim_end();
        if bare == "#" || text.starts_with("# ") {
            continue;
        }
        if text.starts_with("##") {
            out.push_str(&line[..line.len() - text.len()]);
            out.push_str(&text[1..]);
        } else {
            out.push_str(line);
        }
    }
    // The blank line before hidden ones at the end.
    let end = out.trim_end().len();
    out.truncate(end);
    out.push('\n');
    out.into()
}

/// `html` with a link on each heading to itself, and tables in a box that
/// scrolls when they're wider than the page. (Text in it is escaped, so
/// these tags are only the ones Markdown wrote.)
fn decorate(html: &str, headings: &[Heading]) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 16);
    let mut rest = html;
    for h in headings.iter().filter(|h| !h.id.is_empty()) {
        let close = format!("</h{}>", h.level);
        let mut id = String::new();
        escape_html(&h.id, &mut id);
        let open = format!("<h{} id=\"{id}\">", h.level);
        let Some(end) = rest
            .find(&open)
            .and_then(|at| rest[at..].find(&close).map(|i| at + i))
        else {
            continue;
        };
        out.push_str(&rest[..end]);
        if h.level > 1 {
            out.push_str(&format!(
                " <a class=\"anchor\" href=\"#{id}\" aria-label=\"Link to this section\">#</a>"
            ));
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out.replace(
        "<table>\n",
        "<div class=\"table\" role=\"region\" aria-label=\"Table\" tabindex=\"0\"><table>\n",
    )
    .replace("</table>\n", "</table></div>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rustdocs_hidden_lines_are_hidden() {
        assert_eq!(
            without_hidden_lines("# use a;\nlet x = 1;\n#\n    ## y\n#[test]\n\n# Ok(())\n"),
            "let x = 1;\n    # y\n#[test]\n"
        );
    }

    #[test]
    fn rustdocs_attributes_are_rust() {
        assert_eq!(language("rust,no_run"), "rust");
        assert_eq!(language("ignore"), "rust");
        assert_eq!(language("sh"), "sh");
        assert_eq!(language(""), "");
    }

    #[test]
    fn ids_are_those_of_the_html() {
        let doc = parse("# A\n\n> ## A\n\n- ## `b` & c\n");
        let html = doc.to_html_with(&HtmlOptions::default().with_heading_ids(true));
        for h in headings(&doc) {
            assert!(
                html.contains(&format!("id=\"{}\"", h.id)),
                "{h:?} in {html}"
            );
        }
    }
}
