//! `--help`, from the spec.

use crate::spec::{Arg, Command, Kind};
use std::fmt::Write;

/// The help for the command at `path` under `root`, for a program run as
/// `prog` (`forgo-greet`, or `forgo greet` under forgo), wrapped to
/// `width` columns.
pub fn help(root: &Command, path: &[String], prog: &str, width: usize) -> String {
    let cmd = root.at(path).unwrap_or(root);
    let mut out = String::new();
    if !cmd.about.is_empty() {
        out.push_str(&wrap(&cmd.about, 0, width));
        out.push('\n');
    }
    if let Some(long) = &cmd.long_about {
        for para in long.split("\n\n") {
            out.push('\n');
            out.push_str(&wrap(para.trim(), 0, width));
            out.push('\n');
        }
    }
    let _ = writeln!(out, "\nUsage: {}", usage(root, path, prog));
    let commands: Vec<(String, &str)> = cmd
        .commands
        .iter()
        .filter(|c| !c.hidden)
        .map(|c| (c.name.clone(), c.about.as_str()))
        .collect();
    section(&mut out, "Commands", &commands, width);
    let positionals: Vec<(String, String)> = cmd
        .args
        .iter()
        .filter(|a| a.kind == Kind::Positional && !a.hidden)
        .map(|a| (positional(a), details(a)))
        .collect();
    section(&mut out, "Arguments", &as_refs(&positionals), width);
    let mut options: Vec<(String, String)> = in_force(root, path)
        .into_iter()
        .filter(|a| a.kind != Kind::Positional && !a.hidden)
        .map(|a| (option(a), details(a)))
        .collect();
    options.push(("-h, --help".into(), "Show this help".into()));
    if path.is_empty() {
        options.push(("-V, --version".into(), "Show the version".into()));
    }
    section(&mut out, "Options", &as_refs(&options), width);
    if !cmd.examples.is_empty() {
        out.push_str("\nExamples:\n");
        for (line, what) in &cmd.examples {
            let _ = writeln!(out, "  {prog} {line}");
            if !what.is_empty() {
                out.push_str(&wrap(what, 6, width));
                out.push('\n');
            }
        }
    }
    out
}

/// The usage line: `prog sub [OPTIONS] <FILE> [OUT]...`.
pub fn usage(root: &Command, path: &[String], prog: &str) -> String {
    let cmd = root.at(path).unwrap_or(root);
    let mut out = prog.to_string();
    for p in path {
        out.push(' ');
        out.push_str(p);
    }
    // There are always options: --help at least.
    out.push_str(" [OPTIONS]");
    if !cmd.commands.is_empty() {
        out.push_str(" <COMMAND>");
    }
    for a in cmd
        .args
        .iter()
        .filter(|a| a.kind == Kind::Positional && !a.hidden)
    {
        out.push(' ');
        out.push_str(&positional(a));
    }
    out
}

/// The arguments in force at `path`: each command's own, and the globals
/// of the commands above.
pub(crate) fn in_force<'a>(root: &'a Command, path: &[String]) -> Vec<&'a Arg> {
    let mut out: Vec<&Arg> = root.args.iter().collect();
    let mut c = root;
    for name in path {
        let Some(sub) = c.find(name) else { break };
        out.retain(|a| a.global);
        out.extend(sub.args.iter());
        c = sub;
    }
    out
}

pub(crate) fn positional(a: &Arg) -> String {
    let name = a.value_label();
    let dots = if a.multiple { "..." } else { "" };
    if a.required {
        format!("<{name}>{dots}")
    } else {
        format!("[{name}]{dots}")
    }
}

pub(crate) fn option(a: &Arg) -> String {
    let mut s = match a.short {
        Some(c) => format!("-{c}, --{}", a.id),
        None => format!("    --{}", a.id),
    };
    if a.kind == Kind::Option {
        let _ = write!(s, " <{}>", a.value_label());
    }
    s
}

/// The help text, then what else is worth knowing: where else the value
/// can come from, its default, its choices.
pub(crate) fn details(a: &Arg) -> String {
    let mut s = a.help.clone();
    let mut notes = Vec::new();
    if let Some(e) = &a.env {
        notes.push(format!("env: {e}"));
    }
    if let Some(k) = &a.config {
        notes.push(format!("config: {k}"));
    }
    if let Some(d) = &a.default {
        notes.push(format!("default: {d}"));
    }
    if !a.choices.is_empty() {
        notes.push(format!("one of: {}", a.choices.join(", ")));
    }
    if a.required && a.kind != Kind::Positional {
        notes.push("required".into());
    }
    for n in notes {
        if !s.is_empty() {
            s.push(' ');
        }
        // Kept on one line where it fits: see `wrap`.
        let _ = write!(s, "[{}]", n.replace(' ', NBSP));
    }
    s
}

fn as_refs(rows: &[(String, String)]) -> Vec<(String, &str)> {
    rows.iter().map(|(l, r)| (l.clone(), r.as_str())).collect()
}

/// A titled list of `left  right` rows, the right side aligned and
/// wrapped.
fn section(out: &mut String, title: &str, rows: &[(String, &str)], width: usize) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n{title}:");
    let left = rows
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0)
        .min(28);
    let indent = 2 + left + 2;
    for (l, r) in rows {
        let n = l.chars().count();
        if r.is_empty() {
            let _ = writeln!(out, "  {l}");
        } else if n > left {
            let _ = writeln!(out, "  {l}");
            let _ = writeln!(out, "{}", wrap(r, indent, width));
        } else {
            let text = wrap(r, indent, width);
            let _ = writeln!(out, "  {l}{}{}", " ".repeat(left - n + 2), &text[indent..]);
        }
    }
}

/// Joins words that [`wrap`] keeps together if they fit on a line.
const NBSP: &str = "\u{a0}";

/// `text` wrapped at word boundaries to `width`, each line indented by
/// `indent` spaces. Words joined by [`NBSP`] stay together unless they
/// are longer than a line.
pub(crate) fn wrap(text: &str, indent: usize, width: usize) -> String {
    let room = width.saturating_sub(indent).max(20);
    let mut out = String::new();
    for (k, line) in text.lines().enumerate() {
        if k > 0 {
            out.push('\n');
        }
        let mut col = 0;
        out.push_str(&" ".repeat(indent));
        let words = line.split(' ').filter(|w| !w.is_empty()).flat_map(|w| {
            let parts: Vec<&str> = if w.chars().count() > room {
                w.split(NBSP).collect()
            } else {
                vec![w]
            };
            parts
        });
        for word in words {
            let w = word.chars().count();
            if col > 0 && col + 1 + w > room {
                out.push('\n');
                out.push_str(&" ".repeat(indent));
                col = 0;
            }
            if col > 0 {
                out.push(' ');
                col += 1;
            }
            out.push_str(&word.replace(NBSP, " "));
            col += w;
        }
    }
    out
}
