//! The terminal: whether to use colour, how wide to wrap, and a little
//! ANSI styling.

use std::io::IsTerminal;

/// Whether to colour output, from the environment (read by `var`) and
/// whether the output is a terminal. In order: `FORGO_COLOR` (`always`,
/// `never`, `auto`), then `NO_COLOR` (set: never), `CLICOLOR_FORCE`
/// (set and not `0`: always), `TERM=dumb` (never), then the terminal.
pub fn color(is_terminal: bool, var: impl Fn(&str) -> Option<String>) -> bool {
    match var("FORGO_COLOR").as_deref() {
        Some("always") => return true,
        Some("never") => return false,
        _ => {}
    }
    if var("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return false;
    }
    if var("CLICOLOR_FORCE").is_some_and(|v| !v.is_empty() && v != "0") {
        return true;
    }
    if var("TERM").as_deref() == Some("dumb") {
        return false;
    }
    is_terminal
}

/// Whether to colour standard output.
pub fn stdout_color() -> bool {
    color(std::io::stdout().is_terminal(), |k| std::env::var(k).ok())
}

/// Whether to colour standard error.
pub fn stderr_color() -> bool {
    color(std::io::stderr().is_terminal(), |k| std::env::var(k).ok())
}

/// The width to wrap text at: `COLUMNS`, else 80.
pub fn width() -> usize {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|c| c.parse().ok())
        .filter(|&w: &usize| w >= 20)
        .unwrap_or(80)
}

/// ANSI styles, applied only when on.
///
/// ```
/// use forgo_lib_cli::term::Paint;
///
/// assert_eq!(Paint(true).bold("hi"), "\x1b[1mhi\x1b[0m");
/// assert_eq!(Paint(false).bold("hi"), "hi");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint(pub bool);

impl Paint {
    fn sgr(self, code: &str, s: &str) -> String {
        if self.0 {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }

    /// Bold.
    pub fn bold(self, s: &str) -> String {
        self.sgr("1", s)
    }

    /// Dim.
    pub fn dim(self, s: &str) -> String {
        self.sgr("2", s)
    }

    /// Red: errors.
    pub fn red(self, s: &str) -> String {
        self.sgr("31", s)
    }

    /// Green: success.
    pub fn green(self, s: &str) -> String {
        self.sgr("32", s)
    }

    /// Yellow: warnings.
    pub fn yellow(self, s: &str) -> String {
        self.sgr("33", s)
    }
}
