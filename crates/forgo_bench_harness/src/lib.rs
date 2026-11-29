//! Fair measurement for the forgo_lib_* benchmark crates.
//!
//! Every benchmark crate measures the same way:
//!
//! - **Timing** runs in a binary with the plain system allocator; **memory**
//!   in a separate one with [`alloc::Counting`] installed, so counting
//!   never slows a timed crate.
//! - **A fresh process per sample**, for one crate on one input
//!   ([`child`]). Within an input, the crates' order rotates every round,
//!   so none always runs first or last; each cell is the median of its
//!   samples.
//! - **Conditions are recorded**: each section waits until the load
//!   average is low ([`machine::wait_quiet`]), and records the load, power
//!   and thermal state before and after.
//! - **Runs are saved** as JSON ([`runs`]), and the report renders from
//!   saved runs: a scoreboard ([`score`]) needs three, and judges every
//!   metric over all of them.
//!
//! Not published; built inside each benchmark crate's own lockfile.

pub mod ab;
pub mod alloc;
pub mod child;
pub mod format;
pub mod machine;
pub mod probes;
pub mod runs;
pub mod sample;
pub mod score;
pub mod table;

use std::path::{Path, PathBuf};

/// The arguments every report takes.
pub struct Args {
    /// `run`: measure (saving the run); `render`: print the report from
    /// saved runs. No subcommand: measure once and print.
    pub command: Command,
    pub quick: bool,
    /// Sections to run (empty: all).
    pub only: Vec<String>,
    /// Saved runs to render.
    pub files: Vec<PathBuf>,
    /// Fail (exit 1) if the runs can't be published.
    pub strict: bool,
    /// Measure without waiting for a quiet machine (the load is still
    /// recorded, and such runs can't be published).
    pub no_wait: bool,
    /// Flags this parser doesn't know, for the report to read.
    pub extra: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Run,
    Render,
    RunAndRender,
}

impl Args {
    pub fn parse() -> Args {
        let mut a = Args {
            command: Command::RunAndRender,
            quick: false,
            only: Vec::new(),
            files: Vec::new(),
            strict: false,
            no_wait: false,
            extra: Vec::new(),
        };
        let mut it = std::env::args().skip(1).peekable();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "run" => a.command = Command::Run,
                "render" => a.command = Command::Render,
                "--quick" => a.quick = true,
                "--strict" => a.strict = true,
                "--no-wait" => a.no_wait = true,
                "--only" => {
                    if let Some(v) = it.next() {
                        a.only.extend(v.split(',').map(str::to_string));
                    }
                }
                other if other.starts_with("--") => a.extra.push(other.into()),
                other if a.command == Command::Render => a.files.push(other.into()),
                other => {
                    eprintln!("unknown argument: {other}");
                    std::process::exit(2);
                }
            }
        }
        a
    }

    pub fn wants(&self, section: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|s| s == section)
    }
}

/// A binary built alongside the running one (`measure`, `measure-mem`).
pub fn sibling(name: &str) -> PathBuf {
    let me = std::env::current_exe().expect("current exe");
    me.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// Where a bench crate keeps its saved runs.
pub fn runs_dir(crate_dir: &Path) -> PathBuf {
    crate_dir.join("runs")
}
