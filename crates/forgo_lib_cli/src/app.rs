//! Running a program: parse, answer `--help`, `--version` and forgo's
//! protocol, fill values from the environment and config, call the
//! program, and turn the result into an exit code.

use crate::complete::{self, Shell};
use crate::config::Config;
use crate::dirs::Dirs;
use crate::help::{help, usage};
use crate::manifest::Manifest;
use crate::parse::{Matches, Parsed, Sources, parse_with};
use crate::spec::Command;
use crate::{man, term};
use std::io::Write;
use std::process::ExitCode;

/// Why a program stopped early.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The command line was wrong: the message, then the usage (exit 2).
    Usage(String),
    /// Something failed (exit 1).
    Error(String),
    /// Exit with this code, saying nothing more.
    Exit(u8),
}

impl Failure {
    /// An error with this message.
    pub fn error(message: impl Into<String>) -> Failure {
        Failure::Error(message.into())
    }
}

impl<E: std::error::Error> From<E> for Failure {
    fn from(e: E) -> Failure {
        Failure::Error(e.to_string())
    }
}

/// What a program gets to work with.
pub struct Context<'a> {
    /// The arguments.
    pub matches: Matches,
    /// How it was run: `forgo-greet`, or `forgo greet` under forgo.
    pub prog: String,
    /// forgo's directories, if the home directory was found.
    pub dirs: Option<Dirs>,
    /// The config file.
    pub config: Config,
    /// Whether to colour standard output.
    pub color: bool,
    /// Standard output (or what a test gave [`App::run_with`]).
    pub out: &'a mut dyn Write,
    /// Standard error, likewise.
    pub err: &'a mut dyn Write,
}

impl Context<'_> {
    /// Writes `text` to standard output. A reader that stopped early
    /// (`| head`) isn't an error.
    pub fn print(&mut self, text: &str) -> Result<(), Failure> {
        write_out(self.out, text.as_bytes())
    }

    /// Writes `bytes` to standard output, as [`print`](Context::print)
    /// does text.
    pub fn print_bytes(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        write_out(self.out, bytes)
    }

    /// Writes `text` to standard error: progress and notes, not results.
    pub fn note(&mut self, text: &str) -> Result<(), Failure> {
        write_out(self.err, text.as_bytes())
    }
}

fn write_out(out: &mut dyn Write, bytes: &[u8]) -> Result<(), Failure> {
    match out.write_all(bytes).and_then(|()| out.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(e.into()),
        _ => Ok(()),
    }
}

/// A program: its spec, its version, and what forgo versions it works
/// with (for a plugin).
///
/// ```no_run
/// use forgo_lib_cli::{App, Arg, Command};
///
/// fn main() -> std::process::ExitCode {
///     let cli = Command::new("forgo-greet")
///         .about("Says hello")
///         .arg(Arg::option("name").default("world").config("name"));
///     App::new(cli, env!("CARGO_PKG_VERSION")).run(|mut cx| {
///         cx.print(&format!("hello, {}\n", cx.matches.value("name").unwrap()))
///     })
/// }
/// ```
pub struct App {
    command: Command,
    version: String,
    requires_forgo: Option<String>,
}

/// Where [`App::run_with`] reads and writes, so it can run in a test.
pub struct Io<'a> {
    /// Reads an environment variable.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// Standard output.
    pub out: &'a mut dyn Write,
    /// Standard error.
    pub err: &'a mut dyn Write,
    /// Whether standard output is a terminal.
    pub out_is_terminal: bool,
}

impl App {
    /// The program with spec `command` at `version`.
    pub fn new(command: Command, version: impl Into<String>) -> App {
        App {
            command,
            version: version.into(),
            requires_forgo: None,
        }
    }

    /// The forgo versions this plugin works with (`^0.1`), for its
    /// manifest.
    pub fn requires_forgo(mut self, requirement: impl Into<String>) -> App {
        self.requires_forgo = Some(requirement.into());
        self
    }

    /// The spec.
    pub fn command(&self) -> &Command {
        &self.command
    }

    /// The plugin's name (`greet` for `forgo-greet`), or `None` for forgo
    /// itself.
    pub fn plugin(&self) -> Option<&str> {
        let name = self.command.name.as_str();
        if name == "forgo" {
            None
        } else {
            Some(name.strip_prefix("forgo-").unwrap_or(name))
        }
    }

    /// Runs the program on this process's arguments and environment.
    pub fn run(self, main: impl FnOnce(Context<'_>) -> Result<(), Failure>) -> ExitCode {
        let args: Result<Vec<String>, _> = std::env::args_os()
            .skip(1)
            .map(|a| a.into_string())
            .collect();
        let env = |k: &str| std::env::var(k).ok();
        let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
        use std::io::IsTerminal;
        let tty = std::io::stdout().is_terminal();
        let mut io = Io {
            env: &env,
            out: &mut out,
            err: &mut err,
            out_is_terminal: tty,
        };
        let code = match args {
            Ok(args) => self.run_with(&args, &mut io, main),
            Err(bad) => {
                let _ = writeln!(
                    io.err,
                    "{}: an argument isn't valid Unicode: {bad:?}",
                    self.command.name
                );
                2
            }
        };
        ExitCode::from(code)
    }

    /// Runs the program on `args` (without the program's name); returns
    /// the exit code.
    pub fn run_with(
        self,
        args: &[String],
        io: &mut Io<'_>,
        main: impl FnOnce(Context<'_>) -> Result<(), Failure>,
    ) -> u8 {
        let prog = (io.env)("FORGO_INVOKED_AS").unwrap_or_else(|| self.command.name.clone());
        let width = (io.env)("COLUMNS")
            .and_then(|c| c.parse().ok())
            .filter(|&w: &usize| w >= 20)
            .unwrap_or(80);
        // forgo's protocol: what forgo asks its plugins.
        match args.first().map(String::as_str) {
            Some("--forgo-manifest") => {
                let m = Manifest::of(&self.command, &self.version, self.requires_forgo.as_deref());
                return code(write_out(io.out, m.to_toml().as_bytes()), io, &prog);
            }
            Some("--forgo-man") => {
                let Some(dir) = args.get(1) else {
                    let _ = writeln!(io.err, "{prog}: --forgo-man needs a directory");
                    return 2;
                };
                let result = (|| -> Result<(), Failure> {
                    std::fs::create_dir_all(dir)?;
                    for p in man::pages(&self.command, &self.version) {
                        std::fs::write(std::path::Path::new(dir).join(&p.name), p.text)?;
                    }
                    Ok(())
                })();
                return code(result, io, &prog);
            }
            Some("--forgo-completions") => {
                let shell = args.get(1).map(|s| s.parse::<Shell>());
                return match shell {
                    Some(Ok(sh)) => code(
                        write_out(io.out, complete::script(sh, &self.command.name).as_bytes()),
                        io,
                        &prog,
                    ),
                    Some(Err(e)) => {
                        let _ = writeln!(io.err, "{prog}: {e}");
                        2
                    }
                    None => {
                        let _ = writeln!(
                            io.err,
                            "{prog}: --forgo-completions needs a shell: bash, zsh, fish or powershell"
                        );
                        2
                    }
                };
            }
            Some("--forgo-complete") => {
                let Some(Ok(shell)) = args.get(1).map(|s| s.parse::<Shell>()) else {
                    return 2;
                };
                let words: &[String] = args
                    .get(2)
                    .filter(|a| *a == "--")
                    .map_or(&args[2..], |_| &args[3..]);
                return code(
                    write_out(
                        io.out,
                        complete::respond(&self.command, shell, words).as_bytes(),
                    ),
                    io,
                    &prog,
                );
            }
            _ => {}
        }
        let config_path = (io.env)("FORGO_CONFIG_FILE").map(std::path::PathBuf::from);
        let dirs = Dirs::from_env("forgo", crate::dirs::Os::current(), |k| {
            (io.env)(k).map(Into::into)
        });
        let config =
            match config_path.or_else(|| dirs.as_ref().map(|d| d.config.join("config.toml"))) {
                Some(p) => match Config::load(p) {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = writeln!(io.err, "{prog}: {e}");
                        return 1;
                    }
                },
                None => Config::empty(),
            };
        let section: Vec<String> = match self.plugin() {
            None => vec!["forgo".into()],
            Some(p) => vec!["plugins".into(), p.into()],
        };
        let prefix = match self.plugin() {
            None => "FORGO".to_string(),
            Some(p) => format!(
                "FORGO_{}",
                p.to_uppercase()
                    .replace(|c: char| !c.is_ascii_alphanumeric(), "_")
            ),
        };
        let sources = AppSources {
            env: io.env,
            config: &config,
            section: &section,
            prefix: &prefix,
        };
        let matches = match parse_with(&self.command, args, &sources) {
            Ok(Parsed::Run(m)) => m,
            Ok(Parsed::Help(path)) => {
                return code(
                    write_out(io.out, help(&self.command, &path, &prog, width).as_bytes()),
                    io,
                    &prog,
                );
            }
            Ok(Parsed::Version) => {
                return code(
                    write_out(
                        io.out,
                        format!("{} {}\n", self.command.name, self.version).as_bytes(),
                    ),
                    io,
                    &prog,
                );
            }
            Err(e) => {
                let mut sub = prog.clone();
                for p in e.path() {
                    sub.push(' ');
                    sub.push_str(p);
                }
                let _ = writeln!(
                    io.err,
                    "{prog}: {e}\n\nUsage: {}\nRun '{sub} --help' for more.",
                    usage(&self.command, e.path(), &prog)
                );
                return 2;
            }
        };
        let color = term::color(io.out_is_terminal, |k| (io.env)(k));
        let path = matches.path().to_vec();
        let cx = Context {
            matches,
            prog: prog.clone(),
            dirs,
            config,
            color,
            out: &mut *io.out,
            err: &mut *io.err,
        };
        match main(cx) {
            Ok(()) => 0,
            Err(Failure::Usage(m)) => {
                let _ = writeln!(
                    io.err,
                    "{prog}: {m}\n\nUsage: {}",
                    usage(&self.command, &path, &prog)
                );
                2
            }
            Err(Failure::Error(m)) => {
                let _ = writeln!(io.err, "{prog}: {m}");
                1
            }
            Err(Failure::Exit(c)) => c,
        }
    }
}

fn code(result: Result<(), Failure>, io: &mut Io<'_>, prog: &str) -> u8 {
    match result {
        Ok(()) => 0,
        Err(Failure::Error(m) | Failure::Usage(m)) => {
            let _ = writeln!(io.err, "{prog}: {m}");
            1
        }
        Err(Failure::Exit(c)) => c,
    }
}

struct AppSources<'a> {
    env: &'a dyn Fn(&str) -> Option<String>,
    config: &'a Config,
    section: &'a [String],
    prefix: &'a str,
}

impl Sources for AppSources<'_> {
    fn env(&self, name: &str) -> Option<String> {
        (self.env)(name)
    }

    fn config(&self, key: &str) -> Option<String> {
        let section: Vec<&str> = self.section.iter().map(String::as_str).collect();
        self.config.get_in(&section, key)
    }

    fn env_prefix(&self) -> Option<&str> {
        Some(self.prefix)
    }

    fn config_name(&self, key: &str) -> String {
        let mut name = self.section.join(".");
        name.push('.');
        name.push_str(key);
        name
    }
}
