//! `cargo x docs`: see the library documentation (`forgo_docs`).

use forgo_docs::Workspace;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
cargo x docs: the libraries' documentation sites, from their Markdown

Usage:
  cargo x docs [CRATE...] [--api] [--out DIR] [--check]

Without a CRATE, makes every library's site and the workspace's own, which
links to them. A link to a file or a heading that doesn't exist is an error
(exit code 1).

      --api      Add each library's API reference (runs rustdoc)
      --out DIR  Where to write (target/docs)
      --check    Only check the documents; write nothing
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("forgo_docs lives at <workspace>/crates/forgo_docs");
    let mut out: PathBuf = root.join("target/docs");
    let mut check = false;
    let mut api = false;
    let mut crates = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" | "help" => {
                print!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            "--check" => check = true,
            "--api" => api = true,
            "--out" => out = args.next().ok_or("--out: expected a directory")?.into(),
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            name => crates.push(name.to_string()),
        }
    }
    let mut workspace = Workspace::open(root)?;
    workspace.api = api;
    let (files, problems) = forgo_docs::build(&workspace, &crates)?;
    for p in &problems {
        eprintln!("{p}");
    }
    let pages = files
        .iter()
        .filter(|(p, _)| p.extension().is_some_and(|e| e == "html"))
        .count();
    if check {
        println!("{pages} pages checked, {} problems", problems.len());
    } else {
        forgo_docs::write(&files, &out)?;
        if api {
            for site in workspace.sites_of(&crates)? {
                forgo_docs::api::write(&workspace, site, &out)?;
            }
        }
        println!("{pages} pages in {}", out.display());
    }
    Ok(if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
