//! Man pages in roff, from the spec: one for each command.

use crate::help::{details, in_force, option, positional};
use crate::spec::{Command, Kind};
use std::fmt::Write;

/// A man page: its file name (`forgo-greet-wave.1`) and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// The file name, in section 1.
    pub name: String,
    /// The roff source.
    pub text: String,
}

/// The man pages of `root` and each subcommand (not hidden ones), for
/// version `version`. A subcommand's page is named with dashes:
/// `forgo-greet wave` is `forgo-greet-wave(1)`.
pub fn pages(root: &Command, version: &str) -> Vec<Page> {
    let mut out = Vec::new();
    walk(root, root, &mut Vec::new(), version, &mut out);
    out
}

fn walk(root: &Command, cmd: &Command, path: &mut Vec<String>, version: &str, out: &mut Vec<Page>) {
    out.push(page(root, cmd, path, version));
    for sub in cmd.commands.iter().filter(|c| !c.hidden) {
        path.push(sub.name.clone());
        walk(root, sub, path, version, out);
        path.pop();
    }
}

fn page(root: &Command, cmd: &Command, path: &[String], version: &str) -> Page {
    let dashed = core::iter::once(root.name.as_str())
        .chain(path.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join("-");
    let spaced = core::iter::once(root.name.as_str())
        .chain(path.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    let mut t = String::new();
    let _ = writeln!(
        t,
        ".TH {} 1 \"\" \"{} {}\" \"User Commands\"",
        text(&dashed.to_uppercase()),
        text(&root.name),
        text(version)
    );
    let _ = writeln!(t, ".SH NAME\n{} \\- {}", text(&dashed), text(&cmd.about));
    t.push_str(".SH SYNOPSIS\n");
    let _ = write!(t, ".B {}\n[\\fIOPTIONS\\fR]", text(&spaced));
    if !cmd.commands.is_empty() {
        t.push_str(" \\fICOMMAND\\fR");
    }
    for a in cmd
        .args
        .iter()
        .filter(|a| a.kind == Kind::Positional && !a.hidden)
    {
        let _ = write!(t, " {}", text(&positional(a)));
    }
    t.push('\n');
    if let Some(long) = &cmd.long_about {
        t.push_str(".SH DESCRIPTION\n");
        for (k, para) in long.split("\n\n").enumerate() {
            if k > 0 {
                t.push_str(".PP\n");
            }
            let _ = writeln!(t, "{}", text(para.trim()));
        }
    }
    let positionals: Vec<_> = cmd
        .args
        .iter()
        .filter(|a| a.kind == Kind::Positional && !a.hidden)
        .collect();
    if !positionals.is_empty() {
        t.push_str(".SH ARGUMENTS\n");
        for a in positionals {
            let _ = writeln!(
                t,
                ".TP\n\\fI{}\\fR\n{}",
                text(&positional(a)),
                text(&details(a))
            );
        }
    }
    t.push_str(".SH OPTIONS\n");
    for a in in_force(root, path)
        .into_iter()
        .filter(|a| a.kind != Kind::Positional && !a.hidden)
    {
        let _ = writeln!(
            t,
            ".TP\n\\fB{}\\fR\n{}",
            text(option(a).trim_start()),
            text(&details(a))
        );
    }
    t.push_str(".TP\n\\fB\\-h, \\-\\-help\\fR\nShow the help.\n");
    if path.is_empty() {
        t.push_str(".TP\n\\fB\\-V, \\-\\-version\\fR\nShow the version.\n");
    }
    let subs: Vec<_> = cmd.commands.iter().filter(|c| !c.hidden).collect();
    if !subs.is_empty() {
        t.push_str(".SH COMMANDS\n");
        for s in subs {
            let _ = writeln!(
                t,
                ".TP\n\\fB{}\\fR\n{} See \\fB{}\\-{}\\fR(1).",
                text(&s.name),
                text(&s.about),
                text(&dashed),
                text(&s.name)
            );
        }
    }
    if !cmd.examples.is_empty() {
        t.push_str(".SH EXAMPLES\n");
        for (line, what) in &cmd.examples {
            let _ = writeln!(
                t,
                ".TP\n\\fB{} {}\\fR\n{}",
                text(&root.name),
                text(line),
                text(what)
            );
        }
    }
    let envs: Vec<_> = in_force(root, path)
        .into_iter()
        .filter(|a| !a.hidden)
        .filter_map(|a| Some((a.env.clone()?, a)))
        .collect();
    if !envs.is_empty() {
        t.push_str(".SH ENVIRONMENT\n");
        for (name, a) in envs {
            let _ = writeln!(t, ".TP\n\\fB{}\\fR\n{}", text(&name), text(&a.help));
        }
    }
    if !path.is_empty() {
        let _ = writeln!(t, ".SH SEE ALSO\n\\fB{}\\fR(1)", text(&root.name));
    }
    Page {
        name: format!("{dashed}.1"),
        text: t,
    }
}

/// `s` as roff text: backslashes and dashes escaped, and a line starting
/// with `.` or `'` kept from being read as a request.
pub(crate) fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for line in s.split('\n') {
        if !out.is_empty() {
            out.push('\n');
        }
        if line.starts_with('.') || line.starts_with('\'') {
            out.push_str("\\&");
        }
        for c in line.chars() {
            match c {
                '\\' => out.push_str("\\e"),
                '-' => out.push_str("\\-"),
                // Help's unbreakable space (see `help::wrap`): roff wraps
                // on its own.
                '\u{a0}' => out.push(' '),
                _ => out.push(c),
            }
        }
    }
    out
}
