//! Stylesheets: a theme as CSS, for HTML written with classes.
//!
//! For scope classes the stylesheet reproduces VS Code's matching. Each
//! scope is a `<span class="hl-SCOPE">`, nested as scopes nest, and a
//! node of the theme's trie becomes selectors matching the scopes that
//! end at it: `:is([class="hl-a.b"], [class^="hl-a.b."])`, after any
//! parent scopes. Every selector has the same specificity (`:where`), so
//! the order decides: nodes by depth, and within a node its rules from the
//! least specific to the most, as vscode-textmate ranks them. A rule that
//! leaves a setting unset says `inherit`, so the scope keeps what the
//! scopes around it have, and broader rules can't show through.

use super::{Rule, Theme};
use crate::style::{Color, FontStyle};
use std::fmt::Write as _;

/// What a stylesheet from [`Theme::css`] is for: scope classes or short
/// classes, and the selector of the element around the code.
#[derive(Clone, Copy, Debug)]
pub struct CssOptions<'a> {
    selector: &'a str,
    short: bool,
}

impl<'a> CssOptions<'a> {
    /// For [`html::Mode::Scopes`](crate::html::Mode::Scopes).
    pub fn scopes() -> CssOptions<'a> {
        CssOptions {
            selector: ".hl",
            short: false,
        }
    }

    /// For [`html::Mode::Short`](crate::html::Mode::Short).
    pub fn short() -> CssOptions<'a> {
        CssOptions {
            selector: ".hl",
            short: true,
        }
    }

    /// The selector of the element the code is in (`.hl` by default, the
    /// class of the `<pre>` the HTML writer writes): one selector, not a
    /// list. Use another to have several themes on one page (`.dark .hl`),
    /// or put the stylesheet inside a `@media (prefers-color-scheme: dark)`
    /// block.
    pub fn with_selector(mut self, selector: &'a str) -> CssOptions<'a> {
        self.selector = selector;
        self
    }
}

impl Default for CssOptions<'_> {
    fn default() -> Self {
        CssOptions::scopes()
    }
}

impl Theme {
    /// The theme as a stylesheet, for HTML written with classes
    /// ([`html::Options::scopes`](crate::html::Options::scopes) or
    /// [`short`](crate::html::Options::short)).
    ///
    /// ```
    /// use forgo_lib_syntax_highlight::{CssOptions, Theme};
    ///
    /// let theme = Theme::from_vscode_json(r##"{
    ///     "colors": {"editor.foreground": "#24292e", "editor.background": "#ffffff"},
    ///     "tokenColors": [{"scope": "keyword", "settings": {"foreground": "#d73a49"}}]
    /// }"##)?;
    /// let css = theme.css(&CssOptions::scopes());
    /// assert!(css.starts_with(".hl{color:#24292e;background-color:#ffffff}\n"));
    /// assert!(css.contains(
    ///     ".hl :where(:is([class=\"hl-keyword\"],[class^=\"hl-keyword.\"])){color:#d73a49;"
    /// ));
    /// # Ok::<(), forgo_lib_syntax_highlight::Error>(())
    /// ```
    pub fn css(&self, options: &CssOptions<'_>) -> String {
        let mut out = String::new();
        let sel = options.selector;
        let d = self.defaults;
        out.push_str(sel);
        out.push_str("{color:");
        d.foreground.push_hex(&mut out);
        out.push_str(";background-color:");
        d.background.push_hex(&mut out);
        if !d.font_style.is_empty() {
            font(Some(d.font_style), &mut out);
        }
        out.push_str("}\n");
        if options.short {
            self.short_css(sel, &mut out);
        } else {
            self.scope_css(sel, &mut out);
        }
        out
    }

    fn short_css(&self, sel: &str, out: &mut String) {
        let d = self.defaults;
        for (class, stack) in crate::html::short_examples() {
            let scopes: Vec<_> = stack.iter().map(|s| crate::Scope::new(s)).collect();
            let s = self.style(&scopes);
            let mut decl = String::new();
            if s.foreground != d.foreground {
                decl.push_str(";color:");
                s.foreground.push_hex(&mut decl);
            }
            if s.background != d.background {
                decl.push_str(";background-color:");
                s.background.push_hex(&mut decl);
            }
            if s.font_style != d.font_style {
                font(Some(s.font_style), &mut decl);
            }
            if decl.is_empty() {
                continue;
            }
            let _ = writeln!(out, "{sel} .{class}{{{}}}", &decl[1..]);
        }
    }

    fn scope_css(&self, sel: &str, out: &mut String) {
        // Breadth first, so a node comes after every node above it.
        let mut level: Vec<(u32, String)> = vec![(0, String::new())];
        while !level.is_empty() {
            let mut next = Vec::new();
            for (id, name) in &level {
                let node = &self.nodes[*id as usize];
                let mut children: Vec<(&str, u32)> =
                    node.children.iter().map(|(k, &v)| (&**k, v)).collect();
                children.sort_unstable();
                for (atom, child) in children {
                    let child_name = if name.is_empty() && *id == 0 {
                        atom.to_string()
                    } else {
                        format!("{name}.{atom}")
                    };
                    self.node_css(sel, child, &child_name, *id, out);
                    next.push((child, child_name));
                }
            }
            level = next;
        }
    }

    /// The rules for the scopes that end at node `id` (named `name`, under
    /// `parent`).
    fn node_css(&self, sel: &str, id: u32, name: &str, parent: u32, out: &mut String) {
        let node = &self.nodes[id as usize];
        // Rules after the main one (which has no parent scopes, so always
        // matches) never win: they're left out.
        let winners = |c: &[Rule]| {
            let main = c
                .iter()
                .position(|r| r.parents.is_empty())
                .unwrap_or(c.len());
            c[..=main.min(c.len().saturating_sub(1))].to_vec()
        };
        let mine = winners(&node.candidates);
        // A node with no rules of its own matches as its parent does.
        if mine == winners(&self.nodes[parent as usize].candidates) {
            return;
        }
        for rule in mine.iter().rev() {
            out.push_str(sel);
            out.push_str(" :where(");
            // The parent scopes, the outermost first.
            for p in rule.parents.iter().rev() {
                if &**p == ">" {
                    out.push_str("> ");
                } else {
                    matcher(p, out);
                    out.push(' ');
                }
            }
            matcher(name, out);
            out.push_str("){");
            color("color", rule.foreground, out);
            out.push(';');
            color("background-color", rule.background, out);
            font(rule.font_style, out);
            out.push_str("}\n");
        }
    }
}

/// A selector for the scope `name` and the scopes that start with it.
fn matcher(name: &str, out: &mut String) {
    out.push_str(":is([class=\"hl-");
    css_string(name, out);
    out.push_str("\"],[class^=\"hl-");
    css_string(name, out);
    out.push_str(".\"])");
}

/// `s` inside a double-quoted CSS string.
fn css_string(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\a "),
            c if c.is_control() => {
                let _ = write!(out, "\\{:x} ", c as u32);
            }
            c => out.push(c),
        }
    }
}

fn color(property: &str, c: Option<Color>, out: &mut String) {
    out.push_str(property);
    out.push(':');
    match c {
        Some(c) => c.push_hex(out),
        None => out.push_str("inherit"),
    }
}

/// The font properties, each led by `;`: unset is `inherit`.
fn font(f: Option<FontStyle>, out: &mut String) {
    let Some(f) = f else {
        out.push_str(";font-style:inherit;font-weight:inherit;text-decoration:inherit");
        return;
    };
    out.push_str(if f.contains(FontStyle::ITALIC) {
        ";font-style:italic"
    } else {
        ";font-style:normal"
    });
    out.push_str(if f.contains(FontStyle::BOLD) {
        ";font-weight:bold"
    } else {
        ";font-weight:normal"
    });
    out.push_str(
        match (
            f.contains(FontStyle::UNDERLINE),
            f.contains(FontStyle::STRIKETHROUGH),
        ) {
            (true, true) => ";text-decoration:underline line-through",
            (true, false) => ";text-decoration:underline",
            (false, true) => ";text-decoration:line-through",
            (false, false) => ";text-decoration:none",
        },
    );
}
