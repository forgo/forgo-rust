//! What a site's search looks through: each page in sections, one for each
//! heading, as `search.js`. (A script, not JSON, so the pages can read it
//! when they're opened as files.)

use crate::page::{Body, Heading, shown_code};
use forgo_lib_json::Item;
use forgo_lib_markdown::{Block, BlockKind, Document};

/// A heading and the text under it, up to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// The heading's id; empty for what comes before the first.
    pub id: String,
    /// The heading's text.
    pub heading: String,
    /// The text, in one line.
    pub text: String,
}

/// The document's sections, with its `headings`.
pub fn sections(doc: &Document, headings: &[Heading]) -> Vec<Section> {
    let mut out = vec![Section {
        id: String::new(),
        heading: String::new(),
        text: String::new(),
    }];
    walk(doc.root(), &mut headings.iter(), &mut out);
    out.retain(|s| !s.id.is_empty() || !s.text.is_empty());
    out
}

fn walk(block: Block<'_>, headings: &mut std::slice::Iter<'_, Heading>, out: &mut Vec<Section>) {
    for child in block.children() {
        let text = match child.kind() {
            BlockKind::Heading { .. } => {
                let h = headings.next().expect("each heading, in order");
                out.push(Section {
                    id: h.id.clone(),
                    heading: h.text.clone(),
                    text: String::new(),
                });
                continue;
            }
            BlockKind::CodeBlock { info, .. } => shown_code(info, &child.content()).into_owned(),
            BlockKind::HtmlBlock => continue,
            _ => child.plain_text(),
        };
        let into = &mut out.last_mut().expect("one at least").text;
        for word in text.split_whitespace() {
            if !into.is_empty() {
                into.push(' ');
            }
            into.push_str(word);
        }
        walk(child, headings, out);
    }
}

/// `search.js`, from each page's address, name and body: rows of address,
/// page, heading and text.
pub fn index<'a>(pages: impl IntoIterator<Item = (&'a str, &'a str, &'a Body)>) -> String {
    let mut rows = Vec::new();
    for (url, label, body) in pages {
        for s in &body.sections {
            let url = if s.id.is_empty() {
                url.to_string()
            } else {
                format!("{url}#{}", s.id)
            };
            let row = [&url, label, &s.heading, &s.text].map(Item::from);
            rows.push(Item::array(row).to_string());
        }
    }
    format!("window.searchIndex = [\n{}\n];\n", rows.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page;

    #[test]
    fn text_goes_under_its_heading() {
        let doc = page::parse(
            "intro\n\n# A `b`\n\none\ntwo\n\n- three\n\n  ```rust\n  # hidden\n  four\n  ```\n\n\
             | five |\n|---|\n| *six* |\n\n## C\n",
        );
        let sections = sections(&doc, &page::headings(&doc));
        let found: Vec<_> = sections
            .iter()
            .map(|s| (s.id.as_str(), s.heading.as_str(), s.text.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("", "", "intro"),
                ("a-b", "A b", "one two three four five six"),
                ("c", "C", ""),
            ]
        );
    }
}
