//! Shell completion, computed by the program itself from its spec.
//!
//! Each shell gets a short script ([`script`]) that calls the program
//! back as `prog --forgo-complete <shell> -- <words>` on every Tab. The
//! program answers with the candidates ([`respond`]). So completion is
//! never out of date, and there is one engine, in Rust and tested, rather
//! than one per shell. When there's nothing to offer for a value (a
//! file, say), the scripts fall back to the shell's own file completion.

use crate::help::in_force;
use crate::spec::{Arg, Command, Kind};
use std::fmt;
use std::str::FromStr;

/// A shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shell {
    /// Bash, 3.2 or newer.
    Bash,
    /// Zsh.
    Zsh,
    /// Fish.
    Fish,
    /// PowerShell.
    PowerShell,
}

impl Shell {
    /// Every shell.
    pub const ALL: [Shell; 4] = [Shell::Bash, Shell::Zsh, Shell::Fish, Shell::PowerShell];

    /// Its name, as given on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Shell::Bash => "bash",
            Shell::Zsh => "zsh",
            Shell::Fish => "fish",
            Shell::PowerShell => "powershell",
        }
    }
}

impl fmt::Display for Shell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Shell {
    type Err = String;

    fn from_str(s: &str) -> Result<Shell, String> {
        Shell::ALL
            .into_iter()
            .find(|sh| sh.name() == s || (s == "pwsh" && *sh == Shell::PowerShell))
            .ok_or_else(|| format!("unknown shell '{s}': bash, zsh, fish or powershell"))
    }
}

/// One completion: the word, and what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The word.
    pub value: String,
    /// Its description (may be empty).
    pub help: String,
}

/// What can come next: `words` are those after the program's name, the
/// last the one being completed (empty at the start of a new word).
///
/// ```
/// use forgo_lib_cli::{Arg, Command, complete::candidates};
///
/// let cli = Command::new("demo")
///     .arg(Arg::option("theme").choices(["dark", "light"]))
///     .command(Command::new("serve").about("Serve it"))
///     .command(Command::new("stop"));
/// let words = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
/// let values = |c: Vec<_>| c.into_iter().map(|c: forgo_lib_cli::complete::Candidate| c.value).collect::<Vec<_>>();
/// assert_eq!(values(candidates(&cli, &words(&["s"]))), ["serve", "stop"]);
/// assert_eq!(values(candidates(&cli, &words(&["--theme", "l"]))), ["light"]);
/// assert_eq!(values(candidates(&cli, &words(&["--theme=d"]))), ["--theme=dark"]);
/// ```
pub fn candidates(root: &Command, words: &[String]) -> Vec<Candidate> {
    let (current, done) = match words.split_last() {
        Some((c, d)) => (c.as_str(), d),
        None => ("", &[][..]),
    };
    let mut cmd = root;
    let mut path: Vec<String> = Vec::new();
    let mut given: Vec<&str> = Vec::new();
    let mut expecting: Option<&Arg> = None;
    let mut positional = 0;
    let mut rest = false;
    for w in done {
        let active = in_force(root, &path);
        if expecting.take().is_some() {
            continue;
        }
        if !rest && w == "--" {
            rest = true;
        } else if !rest && w.starts_with("--") {
            let (name, value) = match w[2..].split_once('=') {
                Some((n, _)) => (n, true),
                None => (&w[2..], false),
            };
            if let Some(a) = active
                .iter()
                .find(|a| a.kind != Kind::Positional && a.id == name)
            {
                given.push(&a.id);
                if a.kind == Kind::Option && !value {
                    expecting = Some(a);
                }
            }
        } else if !rest && w.len() > 1 && w.starts_with('-') && w.parse::<f64>().is_err() {
            let cluster = &w[1..];
            for (k, c) in cluster.char_indices() {
                let Some(a) = active.iter().find(|a| a.short == Some(c)) else {
                    break;
                };
                given.push(&a.id);
                if a.kind == Kind::Option {
                    if cluster[k + c.len_utf8()..].is_empty() {
                        expecting = Some(a);
                    }
                    break;
                }
            }
        } else if !rest && !cmd.commands.is_empty() {
            if let Some(sub) = cmd.find(w) {
                path.push(sub.name.clone());
                cmd = sub;
                positional = 0;
            }
        } else {
            positional += 1;
        }
    }
    let keep = |v: &str| v.starts_with(current);
    let values = |a: &Arg, prefix: &str| -> Vec<Candidate> {
        a.choices
            .iter()
            .map(|c| Candidate {
                value: format!("{prefix}{c}"),
                help: String::new(),
            })
            .filter(|c| keep(&c.value))
            .collect()
    };
    if let Some(a) = expecting {
        return values(a, "");
    }
    let active = in_force(root, &path);
    if !rest
        && let Some(long) = current.strip_prefix("--")
        && let Some((name, _)) = long.split_once('=')
    {
        return active
            .iter()
            .find(|a| a.kind == Kind::Option && a.id == name)
            .map_or_else(Vec::new, |a| values(a, &format!("--{name}=")));
    }
    if !rest && current.starts_with('-') {
        let mut out: Vec<Candidate> = active
            .iter()
            .filter(|a| a.kind != Kind::Positional && !a.hidden)
            .filter(|a| a.multiple || !given.contains(&a.id.as_str()))
            .map(|a| Candidate {
                value: format!("--{}", a.id),
                help: a.help.clone(),
            })
            .collect();
        out.push(Candidate {
            value: "--help".into(),
            help: "Show the help".into(),
        });
        if path.is_empty() {
            out.push(Candidate {
                value: "--version".into(),
                help: "Show the version".into(),
            });
        }
        out.retain(|c| keep(&c.value));
        return out;
    }
    if !rest && !cmd.commands.is_empty() {
        return cmd
            .commands
            .iter()
            .filter(|c| !c.hidden && keep(&c.name))
            .map(|c| Candidate {
                value: c.name.clone(),
                help: c.about.clone(),
            })
            .collect();
    }
    let slots: Vec<&Arg> = cmd
        .args
        .iter()
        .filter(|a| a.kind == Kind::Positional)
        .collect();
    let slot = slots
        .get(positional)
        .or_else(|| slots.last().filter(|a| a.multiple));
    slot.map_or_else(Vec::new, |a| values(a, ""))
}

/// The answer to `prog --forgo-complete <shell> -- <args>`: for bash and
/// PowerShell `args` is the command line up to the cursor, for zsh and
/// fish its words up to the one being completed; either way starting with
/// the program's name. One candidate a line, as the shell's script reads
/// them.
pub fn respond(root: &Command, shell: Shell, args: &[String]) -> String {
    if args.is_empty() {
        return String::new();
    }
    let mut words = match shell {
        Shell::Bash | Shell::PowerShell => split_line(args.first().map_or("", String::as_str)),
        Shell::Zsh | Shell::Fish => args.to_vec(),
    };
    if words.is_empty() {
        return String::new();
    }
    words.remove(0);
    if words.is_empty() {
        words.push(String::new());
    }
    let current = words.last().cloned().unwrap_or_default();
    let mut out = String::new();
    for c in candidates(root, &words) {
        match shell {
            // Bash breaks words at `=` and `:`, and replaces only what
            // follows the last of them.
            Shell::Bash => {
                let cut = current.rfind(['=', ':']).map_or(0, |i| i + 1);
                out.push_str(&c.value[cut.min(c.value.len())..]);
            }
            Shell::Zsh => {
                out.push_str(&c.value.replace('\\', "\\\\").replace(':', "\\:"));
                if !c.help.is_empty() {
                    out.push(':');
                    out.push_str(&one_line(&c.help));
                }
            }
            Shell::Fish | Shell::PowerShell => {
                out.push_str(&c.value);
                if !c.help.is_empty() {
                    out.push('\t');
                    out.push_str(&one_line(&c.help));
                }
            }
        }
        out.push('\n');
    }
    out
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A command line split into words as a shell would: whitespace between
/// words, quotes and backslashes taken out. A line ending in whitespace
/// ends with an empty word (the one about to be typed).
pub fn split_line(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                started = true;
                for d in chars.by_ref() {
                    if d == '\'' {
                        break;
                    }
                    word.push(d);
                }
            }
            '"' => {
                started = true;
                while let Some(d) = chars.next() {
                    match d {
                        '"' => break,
                        '\\' => word.extend(chars.next()),
                        _ => word.push(d),
                    }
                }
            }
            '\\' => {
                started = true;
                word.extend(chars.next());
            }
            c if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                started = true;
                word.push(c);
            }
        }
    }
    if started || line.ends_with(char::is_whitespace) || words.is_empty() {
        words.push(word);
    }
    words
}

/// The script that hooks `prog`'s completion into `shell`. Load it from
/// a shell's startup file (`source <(prog --forgo-completions bash)`), or
/// let forgo install it.
pub fn script(shell: Shell, prog: &str) -> String {
    let f: String = prog
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    match shell {
        Shell::Bash => format!(
            "# Bash completion for {prog}.\n\
             _{f}_complete() {{\n\
             \x20   local IFS=$'\\n'\n\
             \x20   COMPREPLY=($('{prog}' --forgo-complete bash -- \"${{COMP_LINE:0:$COMP_POINT}}\" 2>/dev/null))\n\
             }}\n\
             complete -o default -F _{f}_complete '{prog}'\n"
        ),
        Shell::Zsh => format!(
            "#compdef {prog}\n\
             # Zsh completion for {prog}.\n\
             _{f}_complete() {{\n\
             \x20   local -a out\n\
             \x20   out=(\"${{(@f)$('{prog}' --forgo-complete zsh -- \"${{(@)words[1,CURRENT]}}\" 2>/dev/null)}}\")\n\
             \x20   out=(${{out:#}})\n\
             \x20   if (( ${{#out}} )); then\n\
             \x20       _describe -t values '{prog}' out\n\
             \x20   else\n\
             \x20       _files\n\
             \x20   fi\n\
             }}\n\
             if [[ ${{zsh_eval_context[-1]}} == loadautofunc ]]; then\n\
             \x20   _{f}_complete \"$@\"\n\
             else\n\
             \x20   compdef _{f}_complete '{prog}'\n\
             fi\n"
        ),
        Shell::Fish => format!(
            "# Fish completion for {prog}.\n\
             function __{f}_complete\n\
             \x20   set -l out ('{prog}' --forgo-complete fish -- (commandline -opc) (commandline -ct) 2>/dev/null)\n\
             \x20   if test (count $out) -gt 0\n\
             \x20       printf '%s\\n' $out\n\
             \x20   else\n\
             \x20       __fish_complete_path (commandline -ct)\n\
             \x20   end\n\
             end\n\
             complete -c '{prog}' -f -a '(__{f}_complete)'\n"
        ),
        Shell::PowerShell => format!(
            "# PowerShell completion for {prog}.\n\
             Register-ArgumentCompleter -Native -CommandName '{prog}' -ScriptBlock {{\n\
             \x20   param($wordToComplete, $commandAst, $cursorPosition)\n\
             \x20   $text = $commandAst.Extent.Text\n\
             \x20   $upTo = $cursorPosition - $commandAst.Extent.StartOffset\n\
             \x20   $line = $text.Substring(0, [Math]::Min($text.Length, $upTo))\n\
             \x20   if ($upTo -gt $text.Length) {{ $line += ' ' }}\n\
             \x20   & '{prog}' --forgo-complete powershell -- $line 2>$null | ForEach-Object {{\n\
             \x20       $value, $help = $_ -split \"`t\", 2\n\
             \x20       if (-not $help) {{ $help = $value }}\n\
             \x20       [System.Management.Automation.CompletionResult]::new($value, $value, 'ParameterValue', $help)\n\
             \x20   }}\n\
             }}\n"
        ),
    }
}
