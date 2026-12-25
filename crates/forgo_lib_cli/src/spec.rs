//! The command spec: commands, their arguments, and their docs. One spec
//! makes the parser, `--help`, man pages, completions and the manifest.

/// A command: a name, docs, arguments and subcommands.
///
/// ```
/// use forgo_lib_cli::{Arg, Command};
///
/// let cli = Command::new("forgo-greet")
///     .about("Says hello")
///     .arg(Arg::flag("loud").short('l').help("Shout it"))
///     .arg(Arg::option("name").short('n').value_name("NAME").default("world"))
///     .command(Command::new("wave").about("Waves instead"));
/// assert_eq!(cli.commands()[0].name(), "wave");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) long_about: Option<String>,
    pub(crate) args: Vec<Arg>,
    pub(crate) commands: Vec<Command>,
    pub(crate) aliases: Vec<String>,
    pub(crate) examples: Vec<(String, String)>,
    pub(crate) hidden: bool,
}

impl Command {
    /// A command called `name`. The top command's name is the program's:
    /// `forgo-<plugin>` for a forgo plugin.
    pub fn new(name: impl Into<String>) -> Command {
        Command {
            name: name.into(),
            about: String::new(),
            long_about: None,
            args: Vec::new(),
            commands: Vec::new(),
            aliases: Vec::new(),
            examples: Vec::new(),
            hidden: false,
        }
    }

    /// What it does, in one line.
    pub fn about(mut self, text: impl Into<String>) -> Command {
        self.about = text.into();
        self
    }

    /// What it does, at length: paragraphs separated by blank lines, for
    /// `--help` and the man page.
    pub fn long_about(mut self, text: impl Into<String>) -> Command {
        self.long_about = Some(text.into());
        self
    }

    /// An argument.
    pub fn arg(mut self, arg: Arg) -> Command {
        self.args.push(arg);
        self
    }

    /// A subcommand.
    pub fn command(mut self, command: Command) -> Command {
        self.commands.push(command);
        self
    }

    /// Another name this subcommand answers to.
    pub fn alias(mut self, name: impl Into<String>) -> Command {
        self.aliases.push(name.into());
        self
    }

    /// An example: the command line (without the program), and what it
    /// does.
    pub fn example(mut self, line: impl Into<String>, what: impl Into<String>) -> Command {
        self.examples.push((line.into(), what.into()));
        self
    }

    /// Left out of help, man pages and completions.
    pub fn hidden(mut self) -> Command {
        self.hidden = true;
        self
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its one-line description.
    pub fn about_text(&self) -> &str {
        &self.about
    }

    /// Its arguments.
    pub fn args(&self) -> &[Arg] {
        &self.args
    }

    /// Its subcommands.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// The subcommand called `name` (or with it as an alias).
    pub fn find(&self, name: &str) -> Option<&Command> {
        self.commands
            .iter()
            .find(|c| c.name == name || c.aliases.iter().any(|a| a == name))
    }

    /// The command at `path` (subcommand names) under this one.
    pub fn at(&self, path: &[String]) -> Option<&Command> {
        path.iter().try_fold(self, |c, name| c.find(name))
    }
}

/// What kind of argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `--name`, on or off (or counted, if given more than once).
    Flag,
    /// `--name VALUE`.
    Option,
    /// A value by position.
    Positional,
}

/// An argument of a [`Command`].
///
/// ```
/// use forgo_lib_cli::Arg;
///
/// let theme = Arg::option("theme")
///     .short('t')
///     .value_name("THEME")
///     .help("The colour theme")
///     .choices(["dark", "light"])
///     .default("dark")
///     .config("theme");
/// assert_eq!(theme.id(), "theme");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arg {
    pub(crate) id: String,
    pub(crate) kind: Kind,
    pub(crate) short: Option<char>,
    pub(crate) help: String,
    pub(crate) value_name: Option<String>,
    pub(crate) required: bool,
    pub(crate) multiple: bool,
    pub(crate) default: Option<String>,
    pub(crate) env: Option<String>,
    pub(crate) config: Option<String>,
    pub(crate) choices: Vec<String>,
    pub(crate) global: bool,
    pub(crate) hidden: bool,
}

impl Arg {
    fn new(id: impl Into<String>, kind: Kind) -> Arg {
        Arg {
            id: id.into(),
            kind,
            short: None,
            help: String::new(),
            value_name: None,
            required: false,
            multiple: false,
            default: None,
            env: None,
            config: None,
            choices: Vec::new(),
            global: false,
            hidden: false,
        }
    }

    /// `--id`: on when given.
    pub fn flag(id: impl Into<String>) -> Arg {
        Arg::new(id, Kind::Flag)
    }

    /// `--id VALUE` (or `--id=VALUE`).
    pub fn option(id: impl Into<String>) -> Arg {
        Arg::new(id, Kind::Option)
    }

    /// A value by position, in the order the positionals are declared.
    pub fn positional(id: impl Into<String>) -> Arg {
        Arg::new(id, Kind::Positional)
    }

    /// `-c` as well as `--id`.
    pub fn short(mut self, c: char) -> Arg {
        self.short = Some(c);
        self
    }

    /// What it means, in a line or two.
    pub fn help(mut self, text: impl Into<String>) -> Arg {
        self.help = text.into();
        self
    }

    /// The name of its value in help (`--key <HEX>`); the id in capitals
    /// by default.
    pub fn value_name(mut self, name: impl Into<String>) -> Arg {
        self.value_name = Some(name.into());
        self
    }

    /// It must be given (on the command line, or by its environment
    /// variable or config key).
    pub fn required(mut self) -> Arg {
        self.required = true;
        self
    }

    /// It can be given more than once (a positional: takes every value
    /// left).
    pub fn multiple(mut self) -> Arg {
        self.multiple = true;
        self
    }

    /// Its value when it isn't given anywhere.
    pub fn default(mut self, value: impl Into<String>) -> Arg {
        self.default = Some(value.into());
        self
    }

    /// Read from environment variable `name` when not on the command line.
    pub fn env(mut self, name: impl Into<String>) -> Arg {
        self.env = Some(name.into());
        self
    }

    /// Read from config key `key` (in the program's config section) when
    /// not on the command line or in the environment. For a forgo plugin
    /// it is also read from `FORGO_<PLUGIN>_<KEY>`.
    pub fn config(mut self, key: impl Into<String>) -> Arg {
        self.config = Some(key.into());
        self
    }

    /// The only values it accepts.
    pub fn choices<S: Into<String>>(mut self, values: impl IntoIterator<Item = S>) -> Arg {
        self.choices = values.into_iter().map(Into::into).collect();
        self
    }

    /// Accepted by every subcommand too.
    pub fn global(mut self) -> Arg {
        self.global = true;
        self
    }

    /// Left out of help, man pages and completions.
    pub fn hidden(mut self) -> Arg {
        self.hidden = true;
        self
    }

    /// Its id: its long name, or a positional's name.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// What kind of argument it is.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Its help text.
    pub fn help_text(&self) -> &str {
        &self.help
    }

    /// Its short form.
    pub fn short_name(&self) -> Option<char> {
        self.short
    }

    /// The values it accepts (empty: any).
    pub fn choice_list(&self) -> &[String] {
        &self.choices
    }

    /// The name of its value, as help shows it.
    pub fn value_label(&self) -> String {
        self.value_name
            .clone()
            .unwrap_or_else(|| self.id.to_uppercase().replace('-', "_"))
    }
}
