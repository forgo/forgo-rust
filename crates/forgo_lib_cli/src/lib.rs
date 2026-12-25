//! Command-line programs from one spec: the parser, `--help`, man pages,
//! shell completions and forgo's plugin manifest all come from the same
//! [`Command`], so the docs can't drift from what the program does.
//!
//! ```
//! use forgo_lib_cli::{Arg, Command, Parsed, help, parse};
//!
//! let cli = Command::new("forgo-greet")
//!     .about("Says hello")
//!     .arg(Arg::flag("loud").short('l').help("Shout it"))
//!     .arg(Arg::option("name").short('n').help("Who to greet").default("world"));
//!
//! let Parsed::Run(m) = parse(&cli, &["-l", "--name", "you"]).unwrap() else { panic!() };
//! assert!(m.flag("loud"));
//! assert_eq!(m.value("name"), Some("you"));
//!
//! let err = parse(&cli, &["--nmae", "you"]).unwrap_err();
//! assert_eq!(err.to_string(), "unknown option '--nmae' (did you mean '--name'?)");
//!
//! assert!(help::help(&cli, &[], "forgo-greet", 80).contains("-n, --name <NAME>  Who to greet [default: world]"));
//! ```
//!
//! - [`Command`] and [`Arg`]: the spec. Flags, options, positionals,
//!   subcommands; defaults, choices, environment variables and config
//!   keys; docs and examples.
//! - [`parse`] and [`parse_with`]: a command line against the spec, with
//!   suggestions for typos. Values not on the command line come from the
//!   environment, then the config file, then the default.
//! - [`App`]: a whole program. Answers `--help`, `--version` and forgo's
//!   plugin protocol, reads the config, prints errors with the usage, and
//!   gives the exit code: 0, 1 for an error, 2 for a usage mistake.
//! - [`help`], [`man`], [`complete`] and [`manifest`]: what the spec
//!   generates.
//! - [`dirs`] and [`config`]: where forgo keeps things, and its
//!   `config.toml`.
//! - [`term`], [`secret`], [`progress`] and [`flow`]: colour, secrets
//!   piped in on standard input, progress on standard error, and prompts
//!   written as state machines.
//!
//! No dependencies but forgo's own (TOML, state machines), no `unsafe`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

mod app;
pub mod complete;
pub mod config;
pub mod dirs;
pub mod flow;
pub mod help;
pub mod man;
pub mod manifest;
mod parse;
pub mod progress;
pub mod secret;
mod spec;
pub mod term;

pub use app::{App, Context, Failure, Io};
pub use parse::{Error, ErrorKind, Matches, NoSources, Parsed, Source, Sources, parse, parse_with};
pub use spec::{Arg, Command, Kind};
