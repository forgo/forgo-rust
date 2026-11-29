//! Update a GitHub Actions workflow in place, the way a maintenance bot
//! would: every job at once with wildcard paths, keeping every comment and
//! blank line.
//!
//! ```sh
//! cargo run -p forgo_lib_yaml --example ci_config_editor
//! ```

use forgo_lib_yaml::{Document, Elem, Mapping};

const WORKFLOW: &str = "\
# Continuous integration
name: CI

on:
  push:
    branches: [main]
  pull_request:

jobs:
  # Build and test
  test:
    runs-on: ubuntu-22.04
    steps:
      - uses: actions/checkout@v3
      - run: cargo test --locked

  # Lints
  lint:
    runs-on: ubuntu-22.04   # the cheapest runner
    steps:
      - uses: actions/checkout@v3
      - run: cargo clippy -- -D warnings
";

fn main() -> Result<(), forgo_lib_yaml::Error> {
    let mut doc = Document::parse(WORKFLOW)?;

    // Every job's runner: `*` matches each job. A wildcard edit changes
    // every match, or (if one fails) none.
    doc.set("jobs.*.runs-on", "ubuntu-24.04")?;

    // Bump one action wherever it's used: `steps[*]` is every step.
    for (path, uses) in doc.select_mut("jobs.*.steps[*].uses") {
        if uses
            .as_str()
            .is_some_and(|u| u.starts_with("actions/checkout@"))
        {
            println!("bumping {path}");
            uses.set("actions/checkout@v4");
        }
    }

    // Add a step after the checkout in every job.
    doc.edit_array("jobs.*.steps", |steps| {
        let mut cache = Mapping::new();
        cache.set("uses", "Swatinem/rust-cache@v2");
        steps.insert(1, cache.into());
    })?;

    // Run on release branches too, and on a schedule.
    doc.edit_array("on.push.branches", |branches| {
        branches.push(Elem::from("release/**"))
    })?;
    let mut nightly = Mapping::new();
    nightly.set("cron", "0 3 * * *");
    doc.set("on.schedule", Elem::from_iter([nightly]))?;

    let written = doc.to_string();
    print!("{written}");

    // Only the edited lines changed.
    let expected = WORKFLOW
        .replace("ubuntu-22.04", "ubuntu-24.04")
        .replace("actions/checkout@v3", "actions/checkout@v4")
        .replace(
            "      - uses: actions/checkout@v4\n",
            "      - uses: actions/checkout@v4\n      - uses: Swatinem/rust-cache@v2\n",
        )
        .replace("branches: [main]", "branches: [main, release/**]")
        .replace(
            "  pull_request:\n",
            "  pull_request:\n  schedule:\n    - cron: 0 3 * * *\n",
        );
    assert_eq!(written, expected);
    Ok(())
}
