//! [`Document::symbols`]: a document's outline, from the names its grammar
//! marks as defined (`entity.name.function`, `entity.name.type.class`, a
//! Markdown heading's `entity.name.section`), each with the lines it spans.

use crate::document::Document;
use forgo_lib_syntax_highlight::Scope;

/// What a symbol in an outline is.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// A function or method.
    Function,
    /// A class.
    Class,
    /// An interface.
    Interface,
    /// A struct.
    Struct,
    /// An enum.
    Enum,
    /// A trait.
    Trait,
    /// Another named type (an alias, a union).
    Type,
    /// A module or namespace.
    Module,
    /// A section: a heading, in Markdown.
    Section,
}

impl SymbolKind {
    /// Its name: `function`, `class`, `interface`, `struct`, `enum`,
    /// `trait`, `type`, `module`, `section`.
    pub fn name(self) -> &'static str {
        match self {
            SymbolKind::Function => "function",
            SymbolKind::Class => "class",
            SymbolKind::Interface => "interface",
            SymbolKind::Struct => "struct",
            SymbolKind::Enum => "enum",
            SymbolKind::Trait => "trait",
            SymbolKind::Type => "type",
            SymbolKind::Module => "module",
            SymbolKind::Section => "section",
        }
    }

    /// The kind of a name in `scope`, inside `open` (outermost first), if
    /// it's a definition: a function's name in a call isn't, nor a type's
    /// name where it's used (a scope without its kind, as Rust's
    /// `entity.name.type.rust` in `impl S`).
    fn of(scope: &str, open: &[Scope]) -> Option<SymbolKind> {
        let rest = scope.strip_prefix("entity.name.")?;
        let (head, tail) = rest.split_once('.').unwrap_or((rest, ""));
        let inside = |prefix: &str| open.iter().any(|s| s.as_str().starts_with(prefix));
        // Names in a `use` or an import are uses.
        if inside("meta.use") || inside("meta.import") {
            return None;
        }
        let kind = match head {
            "function" if tail.starts_with("support") => return None,
            // A macro's name where `macro_rules!` defines it, not
            // `macro_rules!` itself, nor a macro called.
            "function" if tail.starts_with("macro") => {
                if tail.starts_with("macro.rules") || !inside("meta.macro.rules") {
                    return None;
                }
                SymbolKind::Function
            }
            "function" => SymbolKind::Function,
            "class" => SymbolKind::Class,
            "namespace" | "module" => SymbolKind::Module,
            "section" => SymbolKind::Section,
            "type" => match tail.split('.').next().unwrap_or("") {
                "class" => SymbolKind::Class,
                "interface" => SymbolKind::Interface,
                "struct" => SymbolKind::Struct,
                "enum" => SymbolKind::Enum,
                "trait" => SymbolKind::Trait,
                "module" | "namespace" => SymbolKind::Module,
                "alias" | "union" | "type" => SymbolKind::Type,
                _ => return None,
            },
            _ => return None,
        };
        // Not inside a call.
        let called = open.iter().any(|s| {
            let s = s.as_str();
            s.contains("function-call")
                || s.contains("function.call")
                || s.contains("method-call")
                || s.contains("method.call")
        });
        (!called).then_some(kind)
    }
}

/// A symbol in a document's outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// Its name, as written.
    pub name: String,
    /// What it is.
    pub kind: SymbolKind,
    /// The line its name is on.
    pub line: usize,
    /// Where its name starts on the line, in bytes.
    pub column: usize,
    /// The last line it spans: that of the folding range starting on its
    /// line (or the next), else its own.
    pub end: usize,
    /// How many symbols it's inside.
    pub depth: usize,
}

impl Document<'_> {
    /// The document's outline: each name its grammar marks as defined, in
    /// order, with the lines it spans (from [`folding_ranges`], `tab_size`
    /// columns to a tab) and how deep it is among the others. Highlights
    /// the whole text first.
    ///
    /// [`folding_ranges`]: Document::folding_ranges
    ///
    /// ```
    /// use forgo_lib_code::{Document, Language, SymbolKind};
    ///
    /// let mut doc = Document::new(Language::find("python").unwrap(), "class C:\n    def m(self):\n        f()\n\ndef g():\n    pass\n");
    /// let outline: Vec<_> = doc.symbols(4).into_iter().map(|s| (s.name, s.kind, s.depth)).collect();
    /// assert_eq!(outline, [
    ///     ("C".to_string(), SymbolKind::Class, 0),
    ///     ("m".to_string(), SymbolKind::Function, 1),
    ///     ("g".to_string(), SymbolKind::Function, 0),
    /// ]);
    /// ```
    pub fn symbols(&mut self, tab_size: usize) -> Vec<Symbol> {
        let mut found: Vec<(String, SymbolKind, usize, usize)> = Vec::new();
        for i in 0..self.line_count() {
            for (start, end, scope, open) in self.named(i) {
                if let Some(kind) = SymbolKind::of(scope.as_str(), &open) {
                    let name = self.line(i)[start..end].trim().to_string();
                    if !name.is_empty() {
                        found.push((name, kind, i, start));
                    }
                }
            }
        }
        let ranges = self.folding_ranges(tab_size);
        let end_of = |line: usize| {
            ranges
                .iter()
                .find(|(s, _)| *s == line)
                .or_else(|| ranges.iter().find(|(s, _)| *s == line + 1))
                .map_or(line, |(_, e)| *e)
        };
        let mut open: Vec<usize> = Vec::new();
        found
            .into_iter()
            .map(|(name, kind, line, column)| {
                while open.last().is_some_and(|&e| e < line) {
                    open.pop();
                }
                let end = end_of(line);
                let depth = open.len();
                if end > line {
                    open.push(end);
                }
                Symbol {
                    name,
                    kind,
                    line,
                    column,
                    end,
                    depth,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;

    /// A symbol as the tests check it: name, kind, line, last line, depth.
    type Row = (String, &'static str, usize, usize, usize);

    fn outline(language: &str, text: &str) -> Option<Vec<Row>> {
        let mut doc = Document::new(Language::find(language)?, text);
        Some(
            doc.symbols(4)
                .into_iter()
                .map(|s| (s.name, s.kind.name(), s.line, s.end, s.depth))
                .collect(),
        )
    }

    #[test]
    fn typescript() {
        let Some(o) = outline(
            "typescript",
            "class A {\n  m() {\n    f();\n  }\n}\ninterface I {}\nenum E { X }\ntype T = number;\nfunction g() {}\nconst h = () => 1;\nnamespace N {}\n",
        ) else {
            return;
        };
        let names: Vec<_> = o.iter().map(|s| (s.0.as_str(), s.1, s.4)).collect();
        assert_eq!(
            names,
            [
                ("A", "class", 0),
                ("m", "function", 1),
                ("I", "interface", 0),
                ("E", "enum", 0),
                ("T", "type", 0),
                ("g", "function", 0),
                ("h", "function", 0),
                ("N", "module", 0),
            ]
        );
        // `A` spans its body (the folding range from its line).
        assert_eq!((o[0].2, o[0].3), (0, 3));
    }

    #[test]
    fn rust_and_markdown() {
        if let Some(o) = outline(
            "rust",
            "use std::x::Y;\nstruct S;\nenum E { A }\ntrait T {}\nimpl S {\n    fn m(&self) {\n        g();\n        println!(\"z\");\n    }\n}\nfn g() {}\nmod m {}\nmacro_rules! mm { () => {} }\n",
        ) {
            let names: Vec<_> = o.iter().map(|s| (s.0.as_str(), s.1)).collect();
            // Not the `use`'s paths, `impl S`'s `S`, the variant, the
            // calls, nor `macro_rules!` itself.
            assert_eq!(
                names,
                [
                    ("S", "struct"),
                    ("E", "enum"),
                    ("T", "trait"),
                    ("m", "function"),
                    ("g", "function"),
                    ("m", "module"),
                    ("mm", "function")
                ]
            );
        }
        if let Some(o) = outline("markdown", "# Title\n\n## Part\n\ntext\n") {
            let names: Vec<_> = o.iter().map(|s| (s.0.as_str(), s.1)).collect();
            assert_eq!(names, [("Title", "section"), ("Part", "section")]);
        }
    }
}
