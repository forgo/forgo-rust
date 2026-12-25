//! Parsing a command line against a [`Command`] spec.

use crate::spec::{Arg, Command, Kind};
use std::fmt;
use std::str::FromStr;

/// What a command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
    /// Run the command: what was given.
    Run(Matches),
    /// `-h` or `--help`: help for the command at this path.
    Help(Vec<String>),
    /// `-V` or `--version`, at the top.
    Version,
}

/// Where a value came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The command line.
    CommandLine,
    /// This environment variable.
    Env(String),
    /// This config key.
    Config(String),
    /// The argument's default.
    Default,
}

/// Values from outside the command line: the environment and the config
/// file. See [`parse_with`].
pub trait Sources {
    /// The environment variable `name`.
    fn env(&self, name: &str) -> Option<String> {
        let _ = name;
        None
    }

    /// The config value at `key`, in the program's section.
    fn config(&self, key: &str) -> Option<String> {
        let _ = key;
        None
    }

    /// The prefix for the environment variable of an argument with a
    /// config key: `FORGO_PNGCRYPT` reads `key` from `FORGO_PNGCRYPT_KEY`.
    fn env_prefix(&self) -> Option<&str> {
        None
    }

    /// How messages name `key`: by default the key itself; forgo's
    /// config names its section too (`plugins.pngcrypt.rate`).
    fn config_name(&self, key: &str) -> String {
        key.to_string()
    }
}

/// No values but the command line's and the defaults.
pub struct NoSources;

impl Sources for NoSources {}

/// The arguments given, by id, and the subcommands chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matches {
    path: Vec<String>,
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    id: String,
    /// How messages name it (`'--rate'`, `<FILE>`).
    label: String,
    values: Vec<String>,
    count: usize,
    source: Source,
}

impl Matches {
    /// The subcommands chosen, outermost first (empty: the top command).
    pub fn path(&self) -> &[String] {
        &self.path
    }

    /// The first subcommand chosen.
    pub fn command(&self) -> Option<&str> {
        self.path.first().map(String::as_str)
    }

    fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Whether `id` has a value or was given (flags: turned on).
    pub fn contains(&self, id: &str) -> bool {
        self.entry(id).is_some()
    }

    /// Whether flag `id` is on.
    pub fn flag(&self, id: &str) -> bool {
        self.count(id) > 0
    }

    /// How many times flag `id` was given (`-vvv`: 3).
    pub fn count(&self, id: &str) -> usize {
        self.entry(id).map_or(0, |e| e.count)
    }

    /// The value of `id` (the last, if given several times).
    pub fn value(&self, id: &str) -> Option<&str> {
        self.entry(id)?.values.last().map(String::as_str)
    }

    /// Every value of `id`, in order.
    pub fn values(&self, id: &str) -> &[String] {
        self.entry(id).map_or(&[], |e| &e.values)
    }

    /// The value of `id`, parsed.
    pub fn get<T: FromStr>(&self, id: &str) -> Result<Option<T>, Error>
    where
        T::Err: fmt::Display,
    {
        let Some(v) = self.value(id) else {
            return Ok(None);
        };
        v.parse().map(Some).map_err(|e: T::Err| Error {
            kind: ErrorKind::InvalidValue,
            message: format!(
                "invalid value '{v}' for {}: {e}",
                self.entry(id)
                    .map_or_else(|| format!("'{id}'"), |e| e.label.clone())
            ),
            path: self.path.clone(),
        })
    }

    /// Where the value of `id` came from.
    pub fn source(&self, id: &str) -> Option<&Source> {
        self.entry(id).map(|e| &e.source)
    }

    fn set(&mut self, arg: &Arg, value: Option<String>, source: Source) {
        let (id, multiple) = (arg.id.as_str(), arg.multiple);
        match self.entries.iter_mut().find(|e| e.id == id) {
            Some(e) => {
                e.count += 1;
                if let Some(v) = value {
                    if !multiple {
                        e.values.clear();
                    }
                    e.values.push(v);
                }
            }
            None => self.entries.push(Entry {
                id: id.to_string(),
                label: label(arg),
                values: value.into_iter().collect(),
                count: 1,
                source,
            }),
        }
    }
}

/// A command line that doesn't fit the spec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    message: String,
    path: Vec<String>,
}

/// The kinds of [`Error`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// An option the command doesn't have.
    UnknownOption,
    /// A subcommand the command doesn't have.
    UnknownCommand,
    /// A command that needs a subcommand, without one.
    MissingCommand,
    /// An option without its value.
    MissingValue,
    /// A required argument not given.
    MissingRequired,
    /// A value given to a flag.
    UnexpectedValue,
    /// More positional values than the command takes.
    UnexpectedArgument,
    /// A value not among the choices, or one that doesn't parse.
    InvalidValue,
}

impl Error {
    /// What kind of mistake.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The subcommands chosen before it, so the usage shown is the right
    /// command's.
    pub fn path(&self) -> &[String] {
        &self.path
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Parses `args` (without the program's name) against `command`, with
/// defaults but no environment or config.
///
/// ```
/// use forgo_lib_cli::{Arg, Command, Parsed, parse};
///
/// let cli = Command::new("demo")
///     .arg(Arg::flag("verbose").short('v'))
///     .arg(Arg::option("level").default("1"))
///     .arg(Arg::positional("file").required());
/// let Parsed::Run(m) = parse(&cli, &["-vv", "notes.txt"]).unwrap() else { panic!() };
/// assert_eq!(m.count("verbose"), 2);
/// assert_eq!(m.get::<u8>("level").unwrap(), Some(1));
/// assert_eq!(m.value("file"), Some("notes.txt"));
/// ```
pub fn parse<S: AsRef<str>>(command: &Command, args: &[S]) -> Result<Parsed, Error> {
    parse_with(command, args, &NoSources)
}

/// Parses `args` against `command`, filling arguments not on the command
/// line from `sources`: first the environment, then the config, then the
/// default.
pub fn parse_with<S: AsRef<str>>(
    command: &Command,
    args: &[S],
    sources: &dyn Sources,
) -> Result<Parsed, Error> {
    let mut m = Matches::default();
    let mut cmd = command;
    // The arguments in force: the command's, and its ancestors' globals.
    let mut active: Vec<&Arg> = cmd.args.iter().collect();
    let mut positional = 0;
    let mut rest = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_ref();
        i += 1;
        if !rest && a == "--" {
            rest = true;
            continue;
        }
        if !rest && (a == "-h" || a == "--help") {
            return Ok(Parsed::Help(m.path));
        }
        if !rest && m.path.is_empty() && (a == "-V" || a == "--version") {
            return Ok(Parsed::Version);
        }
        if !rest && a.starts_with("--") {
            let (name, inline) = match a[2..].split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (&a[2..], None),
            };
            let Some(arg) = active
                .iter()
                .find(|x| x.kind != Kind::Positional && x.id == name)
            else {
                let longs = active
                    .iter()
                    .filter(|x| x.kind != Kind::Positional && !x.hidden)
                    .map(|x| x.id.as_str());
                let hint = suggest(name, longs)
                    .map_or(String::new(), |s| format!(" (did you mean '--{s}'?)"));
                return Err(err(
                    ErrorKind::UnknownOption,
                    format!("unknown option '--{name}'{hint}"),
                    &m,
                ));
            };
            if arg.kind == Kind::Flag {
                if inline.is_some() {
                    return Err(err(
                        ErrorKind::UnexpectedValue,
                        format!("'--{name}' is a flag and takes no value"),
                        &m,
                    ));
                }
                m.set(arg, None, Source::CommandLine);
            } else {
                let value = match inline {
                    Some(v) => v,
                    None => take_value(args, &mut i, arg, &m)?,
                };
                m.set(arg, Some(value), Source::CommandLine);
            }
            continue;
        }
        if !rest && a.len() > 1 && a.starts_with('-') && !is_number(a) {
            let cluster = &a[1..];
            for (k, c) in cluster.char_indices() {
                let Some(arg) = active.iter().find(|x| x.short == Some(c)) else {
                    return Err(err(
                        ErrorKind::UnknownOption,
                        format!("unknown option '-{c}'"),
                        &m,
                    ));
                };
                if arg.kind == Kind::Flag {
                    m.set(arg, None, Source::CommandLine);
                    continue;
                }
                // The rest of the cluster is the value (`-tdark`, `-t=dark`).
                let after = &cluster[k + c.len_utf8()..];
                let value = if after.is_empty() {
                    take_value(args, &mut i, arg, &m)?
                } else {
                    after.strip_prefix('=').unwrap_or(after).to_string()
                };
                m.set(arg, Some(value), Source::CommandLine);
                break;
            }
            continue;
        }
        // A word: a subcommand, if the command has them; else a value.
        if !rest && !cmd.commands.is_empty() {
            let Some(sub) = cmd.find(a) else {
                let names = cmd
                    .commands
                    .iter()
                    .filter(|c| !c.hidden)
                    .map(|c| c.name.as_str());
                let hint =
                    suggest(a, names).map_or(String::new(), |s| format!(" (did you mean '{s}'?)"));
                return Err(err(
                    ErrorKind::UnknownCommand,
                    format!("unknown command '{a}'{hint}"),
                    &m,
                ));
            };
            m.path.push(sub.name.clone());
            active.retain(|x| x.global);
            active.extend(sub.args.iter());
            cmd = sub;
            positional = 0;
            continue;
        }
        let slots: Vec<&Arg> = cmd
            .args
            .iter()
            .filter(|x| x.kind == Kind::Positional)
            .collect();
        let Some(slot) = slots.get(positional) else {
            return Err(err(
                ErrorKind::UnexpectedArgument,
                format!("unexpected argument '{a}'"),
                &m,
            ));
        };
        m.set(slot, Some(a.to_string()), Source::CommandLine);
        if !slot.multiple {
            positional += 1;
        }
    }
    if !cmd.commands.is_empty() {
        let names: Vec<&str> = cmd
            .commands
            .iter()
            .filter(|c| !c.hidden)
            .map(|c| c.name.as_str())
            .collect();
        return Err(err(
            ErrorKind::MissingCommand,
            format!("a command is needed: {}", names.join(", ")),
            &m,
        ));
    }
    // Everything not on the command line: environment, config, default;
    // for the arguments of every command on the path, as the parent's
    // own options can come before its subcommand.
    let mut in_force: Vec<&Arg> = Vec::new();
    let mut c = command;
    in_force.extend(c.args.iter());
    for name in &m.path {
        c = c.find(name).expect("a chosen command");
        in_force.extend(c.args.iter());
    }
    for arg in &in_force {
        if !m.contains(&arg.id) {
            fill(&mut m, arg, sources)?;
        }
        if arg.required && !m.contains(&arg.id) {
            return Err(err(
                ErrorKind::MissingRequired,
                format!("{} is required", label(arg)),
                &m,
            ));
        }
        if !arg.choices.is_empty() {
            for v in m.values(&arg.id) {
                if !arg.choices.contains(v) {
                    let hint = suggest(v, arg.choices.iter().map(String::as_str))
                        .map_or(String::new(), |s| format!(" (did you mean '{s}'?)"));
                    let from = match m.source(&arg.id) {
                        Some(s @ (Source::Env(_) | Source::Config(_))) => {
                            format!(" (from {})", where_from(s))
                        }
                        _ => String::new(),
                    };
                    return Err(err(
                        ErrorKind::InvalidValue,
                        format!(
                            "invalid value '{v}' for {}{from}: one of {}{hint}",
                            label(arg),
                            arg.choices.join(", ")
                        ),
                        &m,
                    ));
                }
            }
        }
    }
    Ok(Parsed::Run(m))
}

/// The environment variable an argument is read from, if any.
pub(crate) fn env_name(arg: &Arg, prefix: Option<&str>) -> Option<String> {
    if let Some(e) = &arg.env {
        return Some(e.clone());
    }
    let (key, prefix) = (arg.config.as_ref()?, prefix?);
    let key: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    Some(format!("{prefix}_{key}"))
}

fn fill(m: &mut Matches, arg: &Arg, sources: &dyn Sources) -> Result<(), Error> {
    let found = env_name(arg, sources.env_prefix())
        .and_then(|name| Some((sources.env(&name)?, Source::Env(name))))
        .or_else(|| {
            let key = arg.config.as_ref()?;
            Some((
                sources.config(key)?,
                Source::Config(sources.config_name(key)),
            ))
        });
    if let Some((v, source)) = found {
        if arg.kind == Kind::Flag {
            match truth(&v) {
                Some(true) => m.set(arg, None, source),
                Some(false) => {}
                None => {
                    return Err(err(
                        ErrorKind::InvalidValue,
                        format!(
                            "invalid value '{v}' for {} (from {}): true or false",
                            label(arg),
                            where_from(&source)
                        ),
                        m,
                    ));
                }
            }
        } else {
            m.set(arg, Some(v), source);
        }
        return Ok(());
    }
    if let Some(d) = &arg.default {
        m.set(arg, Some(d.clone()), Source::Default);
    }
    Ok(())
}

fn where_from(s: &Source) -> String {
    match s {
        Source::Env(n) => format!("${n}"),
        Source::Config(k) => format!("config key '{k}'"),
        Source::CommandLine => "the command line".into(),
        Source::Default => "the default".into(),
    }
}

/// A flag's value from the environment or config.
fn truth(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" | "" => Some(false),
        _ => None,
    }
}

fn take_value<S: AsRef<str>>(
    args: &[S],
    i: &mut usize,
    arg: &Arg,
    m: &Matches,
) -> Result<String, Error> {
    match args.get(*i).map(AsRef::as_ref) {
        Some(v) if !(v.starts_with('-') && v.len() > 1 && !is_number(v)) => {
            *i += 1;
            Ok(v.to_string())
        }
        _ => Err(err(
            ErrorKind::MissingValue,
            format!(
                "{} needs a value{}",
                label(arg),
                if arg.short.is_some() || arg.kind == Kind::Option {
                    format!(" (for one starting with '-', write --{}=VALUE)", arg.id)
                } else {
                    String::new()
                }
            ),
            m,
        )),
    }
}

fn err(kind: ErrorKind, message: String, m: &Matches) -> Error {
    Error {
        kind,
        message,
        path: m.path.clone(),
    }
}

/// How an argument is named in messages.
pub(crate) fn label(arg: &Arg) -> String {
    match arg.kind {
        Kind::Positional => format!("<{}>", arg.value_label()),
        _ => format!("'--{}'", arg.id),
    }
}

fn is_number(s: &str) -> bool {
    s.parse::<f64>().is_ok()
}

/// The closest of `options` to `word`, if close enough to be a typo: a
/// few edits away (a swap of neighbours counting as one), or one a prefix
/// of the other.
pub(crate) fn suggest<'a>(word: &str, options: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (word.chars().count() / 3).max(1);
    options
        .map(|o| {
            let prefix =
                o.len() >= 2 && word.len() >= 2 && (o.starts_with(word) || word.starts_with(o));
            (if prefix { 0 } else { distance(word, o) }, o)
        })
        .filter(|&(d, _)| d <= limit)
        .min_by_key(|&(d, _)| d)
        .map(|(_, o)| o)
}

/// Edit distance in characters, a swap of neighbours counting as one
/// edit (optimal string alignment).
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let w = b.len() + 1;
    let mut d = vec![0usize; (a.len() + 1) * w];
    for i in 0..=a.len() {
        d[i * w] = i;
    }
    for (j, x) in d.iter_mut().enumerate().take(w) {
        *x = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[(i - 1) * w + j] + 1)
                .min(d[i * w + j - 1] + 1)
                .min(d[(i - 1) * w + j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[(i - 2) * w + j - 2] + 1);
            }
            d[i * w + j] = v;
        }
    }
    d[a.len() * w + b.len()]
}
