//! [`Painter`]: the style of the scopes open now, as scopes open and
//! close. Each scope stack it meets is a node in a tree, with its style
//! worked out once (as vscode-textmate's `AttributedScopeStack` does), so
//! a stack seen again costs a lookup.

use crate::scope::Scope;
use crate::style::Style;
use crate::theme::Theme;
use std::collections::HashMap;

pub(crate) struct Painter<'t> {
    theme: &'t Theme,
    nodes: Vec<Node>,
    children: HashMap<(u32, Scope), u32>,
    /// The open scopes' nodes; the root first.
    stack: Vec<u32>,
}

struct Node {
    parent: u32,
    /// `None` at the root.
    scope: Option<Scope>,
    style: Style,
}

/// The scopes enclosing a node, the nearest first.
#[derive(Clone)]
struct Path<'a> {
    nodes: &'a [Node],
    at: u32,
}

impl<'a> Iterator for Path<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let node = &self.nodes[self.at as usize];
        let scope = node.scope?;
        self.at = node.parent;
        Some(scope.as_str())
    }
}

impl<'t> Painter<'t> {
    pub(crate) fn new(theme: &'t Theme) -> Painter<'t> {
        Painter {
            theme,
            nodes: vec![Node {
                parent: 0,
                scope: None,
                style: theme.default_style(),
            }],
            children: HashMap::new(),
            stack: vec![0],
        }
    }

    pub(crate) fn theme(&self) -> &'t Theme {
        self.theme
    }

    #[inline]
    fn top(&self) -> u32 {
        *self.stack.last().unwrap_or(&0)
    }

    pub(crate) fn push(&mut self, scope: Scope) {
        let top = self.top();
        let id = match self.children.get(&(top, scope)) {
            Some(&id) => id,
            None => {
                let path = Path {
                    nodes: &self.nodes,
                    at: top,
                };
                let mut style = self.nodes[top as usize].style;
                self.theme.rule(scope.as_str(), path).apply(&mut style);
                let id = self.nodes.len() as u32;
                self.nodes.push(Node {
                    parent: top,
                    scope: Some(scope),
                    style,
                });
                self.children.insert((top, scope), id);
                id
            }
        };
        self.stack.push(id);
    }

    /// Closes the innermost scope; with none open, does nothing.
    pub(crate) fn pop(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
    }

    /// The style of text inside the open scopes.
    #[inline]
    pub(crate) fn style(&self) -> Style {
        self.nodes[self.top() as usize].style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_as_theme_style() {
        let theme = Theme::from_vscode_json(
            r##"{"tokenColors": [
                {"scope": "a", "settings": {"foreground": "#100000"}},
                {"scope": "x a.b", "settings": {"foreground": "#200000"}},
                {"scope": "a.b.c", "settings": {"fontStyle": "bold"}}
            ]}"##,
        )
        .unwrap();
        let mut p = Painter::new(&theme);
        let stacks: &[&[&str]] = &[
            &["a"],
            &["x", "a.b"],
            &["x", "y", "a.b.c"],
            &["a.b.c"],
            &["x", "a.b", "a.b.c"],
        ];
        for &stack in stacks {
            let scopes: Vec<Scope> = stack.iter().map(|s| Scope::new(s)).collect();
            for _ in 0..2 {
                for &s in &scopes {
                    p.push(s);
                }
                assert_eq!(p.style(), theme.style(&scopes), "{stack:?}");
                for _ in &scopes {
                    p.pop();
                }
                assert_eq!(p.style(), theme.default_style());
            }
        }
        p.pop();
        assert_eq!(p.style(), theme.default_style());
    }
}
