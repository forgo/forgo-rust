//! [`Role`] and [`Document::tokens`]: a line in pieces, each with the part
//! it plays, for a view with a palette of its own (a component library's, a
//! terminal's sixteen colours) in place of a VS Code theme.

use crate::document::Document;
use forgo_lib_syntax_highlight::{Render, Scope};
use std::ops::Range;

/// What a piece of code is, coarsely: what most palettes have a colour for.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Nothing of its own: a variable, blanks.
    Text,
    /// A keyword, a storage word (`fn`, `const`), a Markdown heading.
    Keyword,
    /// A function's name.
    Function,
    /// A type's, class's or module's name.
    Type,
    /// A markup tag's name.
    Tag,
    /// A markup attribute's name, a decorator.
    Attribute,
    /// A property's name: a key in CSS, JSON or an object.
    Property,
    /// A string or a regular expression, its quotes too.
    String,
    /// A number, or another constant (`true`, `null`).
    Number,
    /// An escape in a string, a character entity.
    Escape,
    /// A comment, its marks too.
    Comment,
    /// Punctuation and operators.
    Punctuation,
}

impl Role {
    /// Every role, each at the index `role as usize`.
    pub const ALL: [Role; 12] = [
        Role::Text,
        Role::Keyword,
        Role::Function,
        Role::Type,
        Role::Tag,
        Role::Attribute,
        Role::Property,
        Role::String,
        Role::Number,
        Role::Escape,
        Role::Comment,
        Role::Punctuation,
    ];

    /// Its short name, as style sheets have it: `keyword`, `fn`, `attr`, ….
    pub fn name(self) -> &'static str {
        match self {
            Role::Text => "text",
            Role::Keyword => "keyword",
            Role::Function => "fn",
            Role::Type => "type",
            Role::Tag => "tag",
            Role::Attribute => "attr",
            Role::Property => "property",
            Role::String => "string",
            Role::Number => "number",
            Role::Escape => "entity",
            Role::Comment => "comment",
            Role::Punctuation => "punct",
        }
    }

    /// The role a scope gives what's in it, if it gives one.
    fn of(scope: Scope) -> Option<Role> {
        let name = scope.as_str();
        ROLES
            .iter()
            .find(|(prefix, _)| {
                let rest = name.strip_prefix(prefix);
                rest.is_some_and(|r| r.is_empty() || r.starts_with('.'))
            })
            .and_then(|&(_, role)| role)
    }
}

/// Scopes by their first atoms, the narrower ones first. `None`: whatever
/// it's in decides (a string's quotes are the string's).
const ROLES: &[(&str, Option<Role>)] = &[
    ("comment", Some(Role::Comment)),
    ("punctuation.definition.comment", None),
    ("punctuation.definition.string", None),
    ("punctuation.definition.entity", Some(Role::Escape)),
    ("punctuation.definition.tag", Some(Role::Punctuation)),
    ("punctuation.definition.heading", None),
    ("punctuation.support.type.property-name", None),
    ("constant.character.escape", Some(Role::Escape)),
    ("constant.character.entity", Some(Role::Escape)),
    ("constant.other.placeholder", Some(Role::Escape)),
    ("constant", Some(Role::Number)),
    ("string", Some(Role::String)),
    ("meta.template.expression", Some(Role::Text)),
    ("meta.interpolation", Some(Role::Text)),
    ("meta.embedded", Some(Role::Text)),
    ("source", Some(Role::Text)),
    ("keyword.operator.new", Some(Role::Keyword)),
    ("keyword.operator.expression", Some(Role::Keyword)),
    ("keyword.operator.logical.python", Some(Role::Keyword)),
    ("keyword.operator", Some(Role::Punctuation)),
    ("keyword.other.unit", Some(Role::Number)),
    ("keyword", Some(Role::Keyword)),
    ("storage", Some(Role::Keyword)),
    ("variable.language", Some(Role::Keyword)),
    ("markup.heading", Some(Role::Keyword)),
    ("markup.inline.raw", Some(Role::String)),
    ("markup.underline.link", Some(Role::String)),
    ("entity.name.function.decorator", Some(Role::Attribute)),
    ("entity.name.function", Some(Role::Function)),
    ("support.function", Some(Role::Function)),
    ("entity.name.tag", Some(Role::Tag)),
    ("entity.other.attribute-name", Some(Role::Attribute)),
    ("support.type.property-name", Some(Role::Property)),
    ("support.type.vendored.property-name", Some(Role::Property)),
    ("meta.object-literal.key", Some(Role::Property)),
    ("entity.name.type", Some(Role::Type)),
    ("entity.name.class", Some(Role::Type)),
    ("entity.name.namespace", Some(Role::Type)),
    ("entity.name.module", Some(Role::Type)),
    ("entity.other.inherited-class", Some(Role::Type)),
    ("support.type", Some(Role::Type)),
    ("support.class", Some(Role::Type)),
    ("support.constant", Some(Role::Number)),
    ("punctuation", Some(Role::Punctuation)),
    ("meta.brace", Some(Role::Punctuation)),
];

/// A line's pieces as they're rendered.
struct Pieces {
    /// The role inside each open scope.
    open: Vec<Role>,
    out: Vec<(Range<usize>, Role)>,
    at: usize,
}

impl Render for Pieces {
    fn push(&mut self, scope: Scope) {
        let outer = self.open.last().copied().unwrap_or(Role::Text);
        let role = Role::of(scope).unwrap_or(outer);
        // A comment is one all through (a doc comment's tags too).
        let role = if outer == Role::Comment { outer } else { role };
        self.open.push(role);
    }

    fn pop(&mut self) {
        self.open.pop();
    }

    fn text(&mut self, text: &str) {
        let text = text.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            return;
        }
        let role = self.open.last().copied().unwrap_or(Role::Text);
        let end = self.at + text.len();
        match self.out.last_mut() {
            Some((r, last)) if *last == role => r.end = end,
            _ => self.out.push((self.at..end, role)),
        }
        self.at = end;
    }
}

impl Document<'_> {
    /// Line `i` in pieces, as byte ranges of it, each with its [`Role`]:
    /// together the whole line, neighbours never of one role. (The lines
    /// before it are highlighted first, if they aren't.)
    ///
    /// ```
    /// use forgo_lib_code::{Document, Language, Role};
    ///
    /// let mut doc = Document::new(Language::find("rust").unwrap(), "let x = \"a\"; // b");
    /// let roles: Vec<_> = doc.tokens(0).into_iter().map(|(_, r)| r.name()).collect();
    /// assert_eq!(
    ///     roles,
    ///     ["keyword", "text", "punct", "text", "string", "punct", "text", "comment"]
    /// );
    /// ```
    ///
    /// # Panics
    ///
    /// If there's no line `i`.
    pub fn tokens(&mut self, i: usize) -> Vec<(Range<usize>, Role)> {
        let mut pieces = Pieces {
            open: Vec::new(),
            out: Vec::new(),
            at: 0,
        };
        self.render_line(i, &mut pieces);
        pieces.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;

    #[track_caller]
    fn check(language: &str, line: &str, expected: &[(&str, &str)]) {
        let Some(language) = Language::find(language) else {
            return;
        };
        let mut doc = Document::new(language, line);
        let got: Vec<(&str, &str)> = doc
            .tokens(0)
            .into_iter()
            .filter(|(_, role)| *role != Role::Text)
            .map(|(r, role)| (role.name(), &line[r]))
            .collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn roles_are_at_their_indices() {
        for (i, role) in Role::ALL.into_iter().enumerate() {
            assert_eq!(role as usize, i);
        }
    }

    #[test]
    fn roles_by_language() {
        check(
            "typescript",
            "const f = `a${x}\\n`; // {@link b}",
            &[
                ("keyword", "const"),
                ("punct", "="),
                ("string", "`a"),
                ("punct", "${"),
                ("punct", "}"),
                ("entity", "\\n"),
                ("string", "`"),
                ("punct", ";"),
                ("comment", "// {@link b}"),
            ],
        );
        check(
            "json",
            "{ \"a\": [1, true] }",
            &[
                ("punct", "{"),
                ("property", "\"a\""),
                ("punct", ":"),
                ("punct", "["),
                ("number", "1"),
                ("punct", ","),
                ("number", "true"),
                ("punct", "]"),
                ("punct", "}"),
            ],
        );
        check(
            "html",
            "<a href=\"b\">&amp;</a>",
            &[
                ("punct", "<"),
                ("tag", "a"),
                ("attr", "href"),
                ("punct", "="),
                ("string", "\"b\""),
                ("punct", ">"),
                ("entity", "&amp;"),
                ("punct", "</"),
                ("tag", "a"),
                ("punct", ">"),
            ],
        );
        check(
            "python",
            "def f(): return not 1",
            &[
                ("keyword", "def"),
                ("fn", "f"),
                ("punct", "():"),
                ("keyword", "return"),
                ("keyword", "not"),
                ("number", "1"),
            ],
        );
    }

    /// The pieces are the whole line, in every language there is.
    #[test]
    fn pieces_make_up_the_line() {
        for text in ["é \"😀\" // x\r\n\r\n<a>{ y: 1 }</a>\t", ""] {
            for name in [
                "rust",
                "typescript",
                "json",
                "html",
                "css",
                "markdown",
                "plaintext",
            ] {
                let Some(language) = Language::find(name) else {
                    continue;
                };
                let mut doc = Document::new(language, text);
                for i in 0..doc.line_count() {
                    let mut at = 0;
                    for (r, _) in doc.tokens(i) {
                        assert_eq!(r.start, at, "{name}");
                        at = r.end;
                    }
                    assert_eq!(at, doc.line(i).len(), "{name}, line {i}");
                }
            }
        }
    }
}
