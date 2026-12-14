//! Pygments' short token classes (`k`, `s2`, `nf`, …) for TextMate
//! scopes, so stylesheets written for Pygments, Rouge, Chroma and Hugo
//! work as they are.
//!
//! A scope takes the class of the longest prefix in [`CLASSES`]. Inside a
//! comment everything is the comment's; inside a string, everything is
//! the string's but escapes and the delimiters of embedded code, and
//! embedded code (`${…}`) is code again.

use crate::scope::{Scope, prefix_of};

/// (scope prefix, class), searched for the longest prefix.
const CLASSES: &[(&str, &str)] = &[
    ("comment", "c"),
    ("comment.line", "c1"),
    ("comment.block", "cm"),
    ("comment.block.documentation", "cs"),
    ("meta.preprocessor", "cp"),
    ("keyword.control.directive", "cp"),
    ("punctuation.definition.directive", "cp"),
    ("string", "s"),
    ("string.quoted.single", "s1"),
    ("string.quoted.double", "s2"),
    ("string.quoted.docstring", "sd"),
    ("string.quoted.other", "s"),
    ("string.regexp", "sr"),
    ("string.interpolated", "sb"),
    ("string.template", "sb"),
    ("string.other.symbol", "ss"),
    ("constant.other.symbol", "ss"),
    ("constant.character", "sc"),
    ("constant.character.escape", "se"),
    ("constant.character.entity", "ni"),
    ("constant.numeric", "m"),
    ("constant.numeric.integer", "mi"),
    ("constant.numeric.decimal", "mi"),
    ("constant.numeric.float", "mf"),
    ("constant.numeric.hex", "mh"),
    ("constant.numeric.hexadecimal", "mh"),
    ("constant.numeric.octal", "mo"),
    ("constant.numeric.binary", "mb"),
    ("constant.language", "kc"),
    ("constant", "no"),
    ("keyword", "k"),
    ("keyword.control.import", "kn"),
    ("keyword.control.export", "kn"),
    ("keyword.control.from", "kn"),
    ("keyword.other.import", "kn"),
    ("keyword.other.use", "kn"),
    ("keyword.other.package", "kn"),
    ("keyword.operator", "o"),
    ("keyword.operator.word", "ow"),
    ("keyword.operator.logical.python", "ow"),
    ("keyword.operator.new", "ow"),
    ("keyword.operator.expression", "ow"),
    ("storage", "kd"),
    ("storage.type", "kt"),
    ("storage.type.function", "kd"),
    ("storage.type.class", "kd"),
    ("storage.type.struct", "kd"),
    ("storage.type.enum", "kd"),
    ("storage.type.interface", "kd"),
    ("storage.type.trait", "kd"),
    ("storage.type.type", "kd"),
    ("storage.type.namespace", "kd"),
    ("storage.modifier", "kd"),
    ("variable", "nv"),
    ("variable.language", "bp"),
    ("variable.other.constant", "no"),
    ("variable.other.property", "py"),
    ("variable.other.object.property", "py"),
    ("variable.other.member", "py"),
    ("entity.name.function", "nf"),
    ("entity.name.function.decorator", "nd"),
    ("entity.name.function.macro", "fm"),
    ("entity.name.type", "nc"),
    ("entity.name.class", "nc"),
    ("entity.name.struct", "nc"),
    ("entity.name.enum", "nc"),
    ("entity.name.interface", "nc"),
    ("entity.name.trait", "nc"),
    ("entity.other.inherited-class", "nc"),
    ("entity.name.namespace", "nn"),
    ("entity.name.module", "nn"),
    ("entity.name.package", "nn"),
    ("entity.name.tag", "nt"),
    ("entity.name.label", "nl"),
    ("entity.name.constant", "no"),
    ("entity.name.decorator", "nd"),
    ("entity.name.section", "gh"),
    ("entity.other.attribute-name", "na"),
    ("meta.decorator", "nd"),
    ("meta.attribute", "nd"),
    ("support.function", "nb"),
    ("support.function.macro", "fm"),
    ("support.class", "nc"),
    ("support.type", "kt"),
    ("support.type.property-name", "nt"),
    ("support.constant", "no"),
    ("support.variable", "nv"),
    ("markup.heading", "gh"),
    ("markup.bold", "gs"),
    ("markup.italic", "ge"),
    ("markup.inserted", "gi"),
    ("markup.deleted", "gd"),
    ("markup.changed", "gu"),
    ("markup.inline.raw", "sb"),
    ("markup.raw", "sb"),
    ("invalid", "err"),
    ("punctuation", "p"),
];

/// Scopes whose content is code again, inside a string.
const EMBEDDED: &[&str] = &[
    "meta.embedded",
    "meta.interpolation",
    "meta.template.expression",
    "source",
];

/// The delimiters of code embedded in a string: `si`.
const EMBEDDED_DELIMITERS: &[&str] = &[
    "punctuation.section.embedded",
    "punctuation.definition.template-expression",
    "punctuation.section.interpolation",
    "punctuation.definition.interpolation",
];

/// What the open scopes make of the text inside them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Class {
    /// The class, if any.
    pub(crate) class: Option<&'static str>,
    pub(crate) context: Context,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Context {
    Code,
    Comment,
    String,
}

impl Class {
    pub(crate) const ROOT: Class = Class {
        class: None,
        context: Context::Code,
    };

    /// The class inside `scope`, opened inside `self`.
    pub(crate) fn inside(self, scope: Scope) -> Class {
        let name = scope.as_str();
        match self.context {
            Context::Comment => self,
            Context::String => {
                if EMBEDDED.iter().any(|p| prefix_of(p, name)) {
                    return Class::ROOT;
                }
                if EMBEDDED_DELIMITERS.iter().any(|p| prefix_of(p, name)) {
                    return Class {
                        class: Some("si"),
                        ..self
                    };
                }
                match lookup(name) {
                    Some(c @ ("se" | "sr" | "ss")) => Class {
                        class: Some(c),
                        ..self
                    },
                    _ => self,
                }
            }
            Context::Code => match lookup(name) {
                None => self,
                Some(c) => Class {
                    class: Some(c),
                    context: match c.as_bytes()[0] {
                        b'c' => Context::Comment,
                        b's' if c != "sc" => Context::String,
                        _ => Context::Code,
                    },
                },
            },
        }
    }
}

/// The class of the longest prefix of `name` in [`CLASSES`].
fn lookup(name: &str) -> Option<&'static str> {
    CLASSES
        .iter()
        .filter(|(p, _)| prefix_of(p, name))
        .max_by_key(|(p, _)| p.len())
        .map(|&(_, c)| c)
}

/// For each class, scopes that stand for it in a stylesheet: the class's
/// style is the theme's style for them.
pub(crate) fn examples() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut out: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    for &(prefix, class) in CLASSES {
        if out.iter().any(|(c, _)| *c == class) {
            continue;
        }
        // An escape is inside a string.
        let stack = match class {
            "se" => vec!["string.quoted.double", prefix],
            _ => vec![prefix],
        };
        out.push((class, stack));
    }
    out.push((
        "si",
        vec![
            "string.template",
            "punctuation.definition.template-expression.begin",
        ],
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class_of(stack: &[&str]) -> Option<&'static str> {
        stack
            .iter()
            .fold(Class::ROOT, |c, s| c.inside(Scope::new(s)))
            .class
    }

    #[test]
    fn classes() {
        assert_eq!(
            class_of(&["source.rust", "keyword.control.rust"]),
            Some("k")
        );
        assert_eq!(
            class_of(&["source.rust", "keyword.operator.rust"]),
            Some("o")
        );
        assert_eq!(class_of(&["source.rust", "meta.function.rust"]), None);
        assert_eq!(
            class_of(&[
                "comment.line.double-slash.rust",
                "punctuation.definition.comment.rust"
            ]),
            Some("c1")
        );
        assert_eq!(
            class_of(&[
                "string.quoted.double.rust",
                "punctuation.definition.string.begin.rust"
            ]),
            Some("s2")
        );
        assert_eq!(
            class_of(&[
                "string.quoted.double.rust",
                "constant.character.escape.rust"
            ]),
            Some("se")
        );
        assert_eq!(class_of(&["constant.character.rust"]), Some("sc"));
        assert_eq!(
            class_of(&[
                "constant.character.rust",
                "punctuation.definition.character"
            ]),
            Some("p")
        );
        assert_eq!(
            class_of(&[
                "string.template.js",
                "meta.template.expression.js",
                "variable.other.readwrite.js"
            ]),
            Some("nv")
        );
        assert_eq!(
            class_of(&[
                "string.template.js",
                "punctuation.definition.template-expression.begin.js"
            ]),
            Some("si")
        );
        assert_eq!(class_of(&["constant.numeric.integer.decimal"]), Some("mi"));
        assert_eq!(class_of(&["constantly"]), None);
    }

    #[test]
    fn every_class_has_an_example() {
        let ex = examples();
        for &(_, class) in CLASSES {
            assert!(ex.iter().any(|(c, _)| *c == class), "{class}");
        }
        for (class, stack) in &ex {
            assert_eq!(class_of(stack), Some(*class), "{stack:?}");
        }
    }
}
