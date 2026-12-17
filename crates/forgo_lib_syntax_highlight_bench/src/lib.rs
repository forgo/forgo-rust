//! Inputs, contenders and measurements for the syntax highlighting
//! benchmarks.

pub mod editing;
pub mod measure;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The benchmark inputs: name, language (VS Code's id), and what it is.
pub const INPUTS: &[(&str, &str, &str)] = &[
    (
        "vec.rs",
        "rust",
        "Rust's `Vec` (rust-lang/rust, library/alloc/src/vec/mod.rs); its nightly syntax (`const impl`, `[const]` bounds) is past tree-sitter-rust 0.24.2, which reads the whole file as one ERROR node",
    ),
    ("jquery.js", "javascript", "jQuery 3.7.1"),
    (
        "scanner.ts",
        "typescript",
        "TypeScript's scanner (microsoft/TypeScript v5.6.3)",
    ),
    ("argparse.py", "python", "argparse (CPython 3.13.0)"),
    ("server.go", "go", "net/http's server (Go 1.23.0)"),
    ("bootstrap.css", "css", "Bootstrap 5.3.3's stylesheet"),
    ("twitter.json", "json", "the standard JSON benchmark file"),
    ("RELEASES.md", "markdown", "Rust's release notes"),
    (
        "jquery.min.js",
        "javascript",
        "jQuery 3.7.1, minified: a line of 87 KB",
    ),
    (
        "bootstrap.min.css",
        "css",
        "Bootstrap 5.3.3's stylesheet, minified: a line of 233 KB",
    ),
];

/// The 1 KB input of the latency section.
pub const SMALL: &str = "Rust 1 KB";

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Where a real input is, once `scripts/fetch-inputs.sh` has fetched it.
pub fn input_path(name: &str) -> PathBuf {
    crate_dir().join("inputs").join(name)
}

/// An input's text, by name.
pub fn input_text(name: &str) -> Result<String, String> {
    if name == SMALL {
        return Ok(RUST_1K.to_string());
    }
    let path = input_path(name);
    std::fs::read_to_string(&path)
        .map_err(|e| format!("{}: {e} (run scripts/fetch-inputs.sh)", path.display()))
}

/// An input's language.
pub fn input_language(name: &str) -> Option<&'static str> {
    if name == SMALL {
        return Some("rust");
    }
    INPUTS.iter().find(|i| i.0 == name).map(|i| i.1)
}

/// A small Rust module (about 1 KiB), for single calls.
pub const RUST_1K: &str = r#"//! A small module.

use std::collections::HashMap;

/// Counts the words of `text`, ignoring case.
pub fn word_counts(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        if word.is_empty() {
            continue;
        }
        *counts.entry(word.to_lowercase()).or_insert(0) += 1;
    }
    counts
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Circle { radius: f64 },
    Rect { width: f64, height: f64 },
}

impl Shape {
    pub fn area(&self) -> f64 {
        match self {
            Shape::Circle { radius } => std::f64::consts::PI * radius * radius,
            Shape::Rect { width, height } => width * height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        let c = word_counts("a b A, c!");
        assert_eq!(c["a"], 2);
        assert_eq!(Shape::Rect { width: 2.0, height: 3.0 }.area(), 6.0);
    }
}
"#;

// ---------------------------------------------------------------------------
// The highlighters compared
// ---------------------------------------------------------------------------

/// A highlighter under comparison.
pub struct Contender {
    pub name: &'static str,
    pub version: &'static str,
    /// What it runs.
    pub engine: &'static str,
    /// `text` in `language` (VS Code's id) as HTML; `None` if it doesn't
    /// have the language.
    pub html: fn(&str, &str) -> Option<String>,
}

pub const FORGO: &str = "forgo_lib_syntax_highlight";
/// forgo_lib_syntax_highlight with every language on its TextMate grammar
/// (no fast lexers).
pub const FORGO_TEXTMATE: &str = "forgo_lib_syntax_highlight (TextMate)";
pub const SHIKI: &str = "Shiki";

/// The theme of the inline styles.
pub const THEME: &str = "github-dark-default";

fn forgo_html(language: &str, text: &str) -> Option<String> {
    use forgo_lib_syntax_highlight::{Highlighter, Language, Theme, html};
    let language = Language::find(language)?;
    let options = html::Options::inline(Theme::builtin(THEME)?);
    Some(Highlighter::new(language).to_html(text, &options))
}

/// Each input's language on its TextMate grammar, made once.
fn forgo_textmate(language: &str) -> Option<&'static forgo_lib_syntax_highlight::Language> {
    use forgo_lib_syntax_highlight::{Grammars, Language};
    static LANGUAGES: OnceLock<Vec<(&'static str, Language)>> = OnceLock::new();
    let all = LANGUAGES.get_or_init(|| {
        let grammars = Grammars::builtin();
        INPUTS
            .iter()
            .filter_map(|(_, id, _)| {
                let scope = Language::find(id)?.scope();
                Some((*id, grammars.language(scope.as_str())?))
            })
            .collect()
    });
    all.iter().find(|(id, _)| *id == language).map(|(_, l)| l)
}

fn forgo_textmate_html(language: &str, text: &str) -> Option<String> {
    use forgo_lib_syntax_highlight::{Highlighter, Theme, html};
    let language = forgo_textmate(language)?;
    let options = html::Options::inline(Theme::builtin(THEME)?);
    Some(Highlighter::new(language).to_html(text, &options))
}

fn syntect_sets() -> &'static (syntect::parsing::SyntaxSet, syntect::highlighting::ThemeSet) {
    static SETS: OnceLock<(syntect::parsing::SyntaxSet, syntect::highlighting::ThemeSet)> =
        OnceLock::new();
    SETS.get_or_init(|| {
        (
            syntect::parsing::SyntaxSet::load_defaults_newlines(),
            syntect::highlighting::ThemeSet::load_defaults(),
        )
    })
}

/// The token syntect finds a language's syntax by.
fn syntect_token(language: &str) -> Option<&'static str> {
    Some(match language {
        "rust" => "rs",
        "javascript" => "js",
        "python" => "py",
        "go" => "go",
        "css" => "css",
        "json" => "json",
        "markdown" => "md",
        // Sublime's default packages have no TypeScript.
        _ => return None,
    })
}

fn syntect_html(language: &str, text: &str) -> Option<String> {
    let token = syntect_token(language)?;
    let (syntaxes, themes) = syntect_sets();
    let syntax = syntaxes.find_syntax_by_token(token)?;
    syntect::html::highlighted_html_for_string(
        text,
        syntaxes,
        syntax,
        &themes.themes["base16-ocean.dark"],
    )
    .ok()
}

/// The highlight names tree-sitter's queries use: each becomes a class.
const TREE_SITTER_NAMES: &[&str] = &[
    "attribute",
    "comment",
    "constant",
    "constant.builtin",
    "constructor",
    "embedded",
    "escape",
    "function",
    "function.builtin",
    "function.method",
    "keyword",
    "label",
    "module",
    "number",
    "operator",
    "property",
    "punctuation",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.special",
    "string",
    "string.special",
    "tag",
    "type",
    "type.builtin",
    "variable",
    "variable.builtin",
    "variable.parameter",
];

/// A tree-sitter highlight configuration, made once per language.
fn tree_sitter_config(
    language: &str,
) -> Option<&'static tree_sitter_highlight::HighlightConfiguration> {
    use tree_sitter_highlight::HighlightConfiguration;
    fn make(
        language: tree_sitter::Language,
        name: &str,
        highlights: &str,
        injections: &str,
        locals: &str,
    ) -> HighlightConfiguration {
        let mut c = HighlightConfiguration::new(language, name, highlights, injections, locals)
            .expect("a grammar's own queries");
        c.configure(TREE_SITTER_NAMES);
        c
    }
    macro_rules! config {
        ($make:expr) => {{
            static C: OnceLock<HighlightConfiguration> = OnceLock::new();
            Some(C.get_or_init(|| $make))
        }};
    }
    match language {
        "rust" => config!(make(
            tree_sitter_rust::LANGUAGE.into(),
            "rust",
            tree_sitter_rust::HIGHLIGHTS_QUERY,
            tree_sitter_rust::INJECTIONS_QUERY,
            "",
        )),
        "javascript" => config!(make(
            tree_sitter_javascript::LANGUAGE.into(),
            "javascript",
            tree_sitter_javascript::HIGHLIGHT_QUERY,
            tree_sitter_javascript::INJECTIONS_QUERY,
            tree_sitter_javascript::LOCALS_QUERY,
        )),
        "typescript" => config!(make(
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            "typescript",
            &format!(
                "{}\n{}",
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                tree_sitter_javascript::HIGHLIGHT_QUERY
            ),
            "",
            &format!(
                "{}\n{}",
                tree_sitter_typescript::LOCALS_QUERY,
                tree_sitter_javascript::LOCALS_QUERY
            ),
        )),
        "python" => config!(make(
            tree_sitter_python::LANGUAGE.into(),
            "python",
            tree_sitter_python::HIGHLIGHTS_QUERY,
            "",
            "",
        )),
        "go" => config!(make(
            tree_sitter_go::LANGUAGE.into(),
            "go",
            tree_sitter_go::HIGHLIGHTS_QUERY,
            "",
            "",
        )),
        "css" => config!(make(
            tree_sitter_css::LANGUAGE.into(),
            "css",
            tree_sitter_css::HIGHLIGHTS_QUERY,
            "",
            "",
        )),
        "json" => config!(make(
            tree_sitter_json::LANGUAGE.into(),
            "json",
            tree_sitter_json::HIGHLIGHTS_QUERY,
            "",
            "",
        )),
        // Markdown needs its block and inline grammars joined by
        // injections: not set up here.
        _ => None,
    }
}

fn tree_sitter_html(language: &str, text: &str) -> Option<String> {
    use tree_sitter_highlight::{Highlighter, HtmlRenderer};
    static CLASSES: OnceLock<Vec<String>> = OnceLock::new();
    let classes = CLASSES.get_or_init(|| {
        TREE_SITTER_NAMES
            .iter()
            .map(|n| format!("class=\"{}\"", n.replace('.', " ")))
            .collect()
    });
    let config = tree_sitter_config(language)?;
    let mut highlighter = Highlighter::new();
    let events = highlighter
        .highlight(config, text.as_bytes(), None, None, |_| None)
        .ok()?;
    let mut renderer = HtmlRenderer::new();
    renderer
        .render(events, text.as_bytes(), &|h, out: &mut Vec<u8>| {
            out.extend_from_slice(classes[h.0].as_bytes())
        })
        .ok()?;
    String::from_utf8(renderer.html).ok()
}

pub const CONTENDERS: &[Contender] = &[
    Contender {
        name: FORGO,
        version: "this repository",
        engine: "VS Code's TextMate grammars on its own Oniguruma-compatible regex engine, and fast lexers of its own (Rust, JSON) that give the same scopes",
        html: forgo_html,
    },
    Contender {
        name: FORGO_TEXTMATE,
        version: "this repository",
        engine: "the same, every language on its TextMate grammar",
        html: forgo_textmate_html,
    },
    Contender {
        name: "syntect",
        version: "5.3.0",
        engine: "Sublime Text's syntax definitions on fancy-regex (pure Rust; `default-fancy`)",
        html: syntect_html,
    },
    Contender {
        name: "tree-sitter-highlight",
        version: "0.27.3",
        engine: "tree-sitter's parsers (C) and their highlight queries",
        html: tree_sitter_html,
    },
];

/// A contender by name.
pub fn contender(name: &str) -> Option<&'static Contender> {
    CONTENDERS.iter().find(|c| c.name == name)
}

/// Shiki's version, and its driver (run with Node).
pub const SHIKI_VERSION: &str = "4.6.1";

pub fn shiki_driver() -> PathBuf {
    crate_dir().join("other/shiki_driver.mjs")
}

/// Where `other/setup.sh` installs Shiki.
pub fn shiki_modules() -> PathBuf {
    crate_dir().join("target/other/node")
}

/// Whether Shiki is installed (by `other/setup.sh`) and Node is there.
pub fn shiki_installed() -> bool {
    shiki_modules().join("node_modules/shiki").exists()
        && std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
}

/// tree-sitter's C library allocates with `malloc` unless told otherwise:
/// its trees and parse stacks would go uncounted by the measuring
/// allocator. This sends them through Rust's global allocator (with the
/// size in a header before each block), to be counted like the rest. Call
/// it first, before any tree-sitter call.
pub fn count_tree_sitter() {
    use std::alloc::{Layout, alloc, alloc_zeroed, dealloc, realloc};
    use std::ffi::c_void;
    /// The header: the block's size, and malloc's alignment.
    const HEAD: usize = 16;
    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size + HEAD, HEAD).expect("a block's size")
    }
    unsafe fn finish(p: *mut u8, size: usize) -> *mut c_void {
        if p.is_null() {
            std::alloc::handle_alloc_error(layout(size));
        }
        // SAFETY: `p` has room for the header and is aligned for it.
        unsafe {
            p.cast::<usize>().write(size);
            p.add(HEAD).cast()
        }
    }
    unsafe extern "C" fn ts_malloc(size: usize) -> *mut c_void {
        // SAFETY: a non-zero size (the header).
        unsafe { finish(alloc(layout(size)), size) }
    }
    unsafe extern "C" fn ts_calloc(n: usize, size: usize) -> *mut c_void {
        let size = n.checked_mul(size).expect("calloc's size");
        // SAFETY: a non-zero size (the header).
        unsafe { finish(alloc_zeroed(layout(size)), size) }
    }
    unsafe extern "C" fn ts_free(p: *mut c_void) {
        if p.is_null() {
            return;
        }
        // SAFETY: `p` came from one of these functions: its header is
        // before it.
        unsafe {
            let base = p.cast::<u8>().sub(HEAD);
            dealloc(base, layout(base.cast::<usize>().read()));
        }
    }
    unsafe extern "C" fn ts_realloc(p: *mut c_void, size: usize) -> *mut c_void {
        if p.is_null() {
            // SAFETY: as malloc.
            return unsafe { ts_malloc(size) };
        }
        // SAFETY: `p` came from one of these functions: its header is
        // before it.
        unsafe {
            let base = p.cast::<u8>().sub(HEAD);
            let old = base.cast::<usize>().read();
            finish(realloc(base, layout(old), size + HEAD), size)
        }
    }
    // SAFETY: one allocator family, never null (allocation errors abort),
    // malloc's alignment; called before tree-sitter is used, on one thread.
    unsafe {
        tree_sitter::set_allocator(Some(tree_sitter::Allocator {
            malloc: ts_malloc,
            calloc: ts_calloc,
            realloc: ts_realloc,
            free: ts_free,
        }));
    }
}
