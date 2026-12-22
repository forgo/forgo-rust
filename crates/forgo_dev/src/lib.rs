//! `cargo x`: repo-native developer tools for the forgo-rust workspace.
//!
//! `cargo x new` creates a crate under `crates/` and lists it everywhere
//! the workspace keeps a list of crates; `cargo x rm` undoes that. See
//! [`HELP`] for the commands and `README.md` for the conventions.
//!
//! Every command checks everything first and computes every file change
//! before writing any of them (see [`fsx::Plan`]). The lists in the GitHub
//! workflows are edited with [`forgo_lib_yaml`], keeping the rest of each
//! file byte for byte; when that isn't possible the command fails instead
//! of rewriting the file.
//!
//! The binary is a thin wrapper around [`run`], which takes the workspace
//! root as a parameter, so everything here can be tested against a
//! scratch workspace.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod ci;
pub mod cli;
pub mod commands;
pub mod deps;
pub mod docs;
pub mod error;
pub mod fsx;
pub mod metadata;
pub mod names;
pub mod semver;
pub mod templates;
pub mod tomlcmd;
pub mod version;
pub mod workflows;
pub mod workspace;

pub use error::{Error, Result};

use std::path::Path;

/// The help text.
pub const HELP: &str = "\
cargo x: developer tools for the forgo-rust workspace

Usage:
  cargo x new <lib|bin|wasm> <name> [--public]
  cargo x rm [<lib|bin|wasm>] <name> [--yes]
  cargo x version <get|set|bump> <crate> ...
  cargo x toml <get|set> <file> <key> ...
  cargo x semver <command> ...
  cargo x ci matrix
  cargo x deps check
  cargo x docs [CRATE...] [--check]
  cargo x help

new   Create crates/<name> (Cargo.toml, README.md and a source file) and add
      it to the workspace members and the CI matrices; with --public, also
      to the release workflow's choices (and set `publish = true`).
      Names: lib  forgo_lib_<name>
             wasm forgo_lib_<name>_wasm
             bin  any other name (not forgo_lib_*, not *_wasm)
rm    Remove a crate: the reverse of `new`. Without --yes (-y), only shows
      what would change. Refuses forgo_dev, crates that aren't workspace
      members, crates other crates depend on, and crates with uncommitted
      changes.
version  A crate's version: get, set, bump. Setting it also updates the
      requirements on it and Cargo.lock (`cargo x version help`).
toml  Read or set a value in a TOML file, keeping the rest of it
      (`cargo x toml help`).
semver Versions and requirements: validate, explain, compare, sort,
      bump, matches, max, min (`cargo x semver help`).
ci    `matrix`: the crates with a minimum Rust version, for CI.
deps  `check`: every third-party crate in Cargo.lock is allowed.
docs  The libraries' documentation sites, from their Markdown, in
      target/docs; `--check` only checks their links (`cargo x docs --help`).

Crate names use a-z, 0-9 and _, and start with a letter.";

/// Run the `cargo x` command line `args` (without the program name) on the
/// workspace at `root`. Returns the report to print.
pub fn run(args: &[String], root: &Path) -> Result<String> {
    match cli::parse_args(args)? {
        cli::Command::Help => Ok(format!("{HELP}\n")),
        cli::Command::New { kind, name, public } => commands::new_crate(root, kind, &name, public),
        cli::Command::Rm { kind, name, yes } => commands::remove_crate(root, kind, &name, yes),
        cli::Command::Semver(args) => semver::run(&args),
        cli::Command::Version(args) => version::run(root, &args),
        cli::Command::Toml(args) => tomlcmd::run(root, &args),
        cli::Command::Ci(args) => ci::run(root, &args),
        cli::Command::Deps(args) => deps::run(root, &args),
        cli::Command::Docs(args) => docs::run(root, &args),
    }
}
