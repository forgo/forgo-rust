//! Whole programs, run in memory: what they print, their exit codes, and
//! where their settings come from.

mod common;

use common::{spec, words};
use forgo_lib_cli::{App, Failure, Io, Source};
use std::collections::HashMap;

struct Run {
    code: u8,
    out: String,
    err: String,
}

/// Runs the demo with this environment; `main` sees the matches.
fn run(
    args: &[&str],
    env: &[(&str, &str)],
    main: impl FnOnce(forgo_lib_cli::Context<'_>) -> Result<(), Failure>,
) -> Run {
    let env: HashMap<String, String> = env
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let lookup = |k: &str| env.get(k).cloned();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut io = Io {
        env: &lookup,
        out: &mut out,
        err: &mut err,
        out_is_terminal: false,
    };
    let code =
        App::new(spec(), "1.2.3")
            .requires_forgo("^0.1")
            .run_with(&words(args), &mut io, main);
    Run {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn unused(_: forgo_lib_cli::Context<'_>) -> Result<(), Failure> {
    panic!("main shouldn't run")
}

/// A directory of its own under the system's temporary one.
fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("forgo-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn help_version_and_mistakes() {
    let r = run(
        &["hide", "--help"],
        &[("FORGO_INVOKED_AS", "forgo demo")],
        unused,
    );
    assert_eq!(r.code, 0);
    assert!(
        r.out.starts_with(
            "Hide a file in a picture\n\nUsage: forgo demo hide [OPTIONS] <FILE> <COVER>\n"
        ),
        "{}",
        r.out
    );
    let r = run(&["--version"], &[], unused);
    assert_eq!((r.code, r.out.as_str()), (0, "forgo-demo 1.2.3\n"));
    let r = run(
        &["hide", "a", "b", "--froce"],
        &[("FORGO_INVOKED_AS", "forgo demo")],
        unused,
    );
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "forgo demo: unknown option '--froce' (did you mean '--force'?)\n\n\
         Usage: forgo demo hide [OPTIONS] <FILE> <COVER>\n\
         Run 'forgo demo hide --help' for more.\n"
    );
    assert!(r.out.is_empty());
    // The width comes from COLUMNS.
    let narrow = run(&["--help"], &[("COLUMNS", "30")], unused).out;
    assert!(
        narrow.starts_with(
            "Hides files in pictures\n\nHides a file in a PNG's\npixels, encrypted.\n"
        ),
        "{narrow}"
    );
}

#[test]
fn what_main_returns_becomes_the_exit_code() {
    let r = run(&["reveal", "p.png"], &[], |mut cx| {
        assert_eq!(cx.matches.value("picture"), Some("p.png"));
        assert_eq!(cx.prog, "forgo-demo");
        assert!(!cx.color);
        cx.note("working\n")?;
        cx.print("done\n")
    });
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, "done\n", "working\n")
    );
    let r = run(&["reveal", "p.png"], &[], |_| {
        Err(Failure::error("no message in p.png"))
    });
    assert_eq!(
        (r.code, r.err.as_str()),
        (1, "forgo-demo: no message in p.png\n")
    );
    let r = run(&["reveal", "p.png"], &[], |_| {
        Err(Failure::Usage("too many pictures".into()))
    });
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "forgo-demo: too many pictures\n\nUsage: forgo-demo reveal [OPTIONS] <PICTURE> [EXTRA]...\n"
    );
    assert_eq!(
        run(&["reveal", "p.png"], &[], |_| Err(Failure::Exit(7))).code,
        7
    );
    // Errors of any kind convert.
    let r = run(&["reveal", "p.png"], &[], |_| {
        Err(std::fs::read("/nonexistent/forgo").unwrap_err().into())
    });
    assert_eq!(r.code, 1);
    // Colour follows the usual variables.
    run(&["reveal", "p"], &[("FORGO_COLOR", "always")], |cx| {
        assert!(cx.color);
        Ok(())
    });
}

/// The command line beats the environment, which beats the config file,
/// which beats the default.
#[test]
fn settings_in_order_of_precedence() {
    let dir = temp("config");
    let file = dir.join("config.toml");
    std::fs::write(&file, "[plugins.demo]\nrate = 0.4\nlevel = \"best\"\n").unwrap();
    let path = file.to_str().unwrap();
    let got = |args: &[&str], env: &[(&str, &str)]| {
        let mut seen = None;
        let mut env = env.to_vec();
        env.push(("FORGO_CONFIG_FILE", path));
        let r = run(args, &env, |cx| {
            seen = Some((
                cx.matches.value("rate").map(str::to_owned),
                cx.matches.source("rate").cloned(),
                cx.matches.value("level").map(str::to_owned),
                cx.matches.flag("force"),
            ));
            Ok(())
        });
        assert_eq!(r.code, 0, "{}", r.err);
        seen.unwrap()
    };
    let (rate, from, level, force) = got(&["hide", "a", "b"], &[]);
    assert_eq!(
        (rate.as_deref(), level.as_deref(), force),
        (Some("0.4"), Some("best"), false)
    );
    assert_eq!(from, Some(Source::Config("plugins.demo.rate".into())));
    let (rate, from, ..) = got(&["hide", "a", "b"], &[("FORGO_DEMO_RATE", "0.3")]);
    assert_eq!(
        (rate.as_deref(), from),
        (Some("0.3"), Some(Source::Env("FORGO_DEMO_RATE".into())))
    );
    let (rate, from, _, force) = got(
        &["hide", "a", "b", "-r", "0.2"],
        &[("FORGO_DEMO_RATE", "0.3"), ("DEMO_FORCE", "yes")],
    );
    assert_eq!(
        (rate.as_deref(), from, force),
        (Some("0.2"), Some(Source::CommandLine), true)
    );
    // A bad value names where it came from.
    std::fs::write(&file, "[plugins.demo]\nlevel = \"fastest\"\n").unwrap();
    let r = run(&["hide", "a", "b"], &[("FORGO_CONFIG_FILE", path)], unused);
    assert_eq!(r.code, 2);
    assert!(
        r.err.starts_with("forgo-demo: invalid value 'fastest' for '--level' (from config key 'plugins.demo.level'): one of fast, best (did you mean 'fast'?)\n"),
        "{}",
        r.err
    );
    // Without a config file the default.
    std::fs::write(&file, "").unwrap();
    let (rate, from, level, _) = got(&["hide", "a", "b"], &[]);
    assert_eq!(
        (rate.as_deref(), from, level),
        (Some("0.15"), Some(Source::Default), None)
    );
    // A config file that isn't TOML is an error, named.
    std::fs::write(&file, "rate = ").unwrap();
    let r = run(&["hide", "a", "b"], &[("FORGO_CONFIG_FILE", path)], unused);
    assert_eq!(r.code, 1);
    assert!(r.err.starts_with("forgo-demo: "), "{}", r.err);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_forgo_asks_a_plugin() {
    let r = run(&["--forgo-manifest"], &[], unused);
    assert_eq!(r.code, 0);
    let m = forgo_lib_cli::manifest::Manifest::parse(&r.out).unwrap();
    assert_eq!(
        (
            m.name.as_str(),
            m.version.as_str(),
            m.requires_forgo.as_deref()
        ),
        ("demo", "1.2.3", Some("^0.1"))
    );

    let dir = temp("man");
    let r = run(&["--forgo-man", dir.to_str().unwrap()], &[], unused);
    assert_eq!(r.code, 0, "{}", r.err);
    let mut made: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    made.sort();
    assert_eq!(
        made,
        ["forgo-demo-hide.1", "forgo-demo-reveal.1", "forgo-demo.1"]
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(run(&["--forgo-man"], &[], unused).code, 2);

    let r = run(&["--forgo-completions", "zsh"], &[], unused);
    assert!(r.out.starts_with("#compdef forgo-demo\n"), "{}", r.out);
    let r = run(&["--forgo-completions", "tcsh"], &[], unused);
    assert_eq!(r.code, 2);
    assert!(!r.err.is_empty());

    let r = run(
        &[
            "--forgo-complete",
            "zsh",
            "--",
            "forgo-demo",
            "hide",
            "--fo",
        ],
        &[],
        unused,
    );
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "--force:Overwrite the output\n")
    );
    let r = run(
        &["--forgo-complete", "bash", "--", "forgo-demo --color=al"],
        &[],
        unused,
    );
    assert_eq!(r.out, "always\n");
}

#[test]
fn which_program_is_a_plugin() {
    assert_eq!(App::new(spec(), "1").plugin(), Some("demo"));
    assert_eq!(
        App::new(forgo_lib_cli::Command::new("forgo"), "1").plugin(),
        None
    );
}
