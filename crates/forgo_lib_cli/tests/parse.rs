//! The parser: every form of argument, subcommands, sources in order of
//! precedence, and every kind of mistake, with its message.

mod common;

use common::{spec, words};
use forgo_lib_cli::{ErrorKind, Matches, Parsed, Source, Sources, parse, parse_with};

fn run(args: &[&str]) -> Matches {
    match parse(&spec(), &words(args)) {
        Ok(Parsed::Run(m)) => m,
        other => panic!("{args:?}: {other:?}"),
    }
}

fn fail(args: &[&str]) -> (ErrorKind, String) {
    let e = parse(&spec(), &words(args)).unwrap_err();
    (e.kind(), e.to_string())
}

#[test]
fn every_form_of_argument() {
    let m = run(&[
        "hide",
        "a.txt",
        "b.png",
        "-o",
        "out.png",
        "--rate=0.5",
        "-vf",
        "--level",
        "best",
    ]);
    assert_eq!(m.path(), ["hide"]);
    assert_eq!(m.command(), Some("hide"));
    assert_eq!(m.value("file"), Some("a.txt"));
    assert_eq!(m.value("cover"), Some("b.png"));
    assert_eq!(m.value("out"), Some("out.png"));
    assert_eq!(m.get::<f64>("rate").unwrap(), Some(0.5));
    assert!(m.flag("verbose") && m.flag("force"));
    assert_eq!(m.value("level"), Some("best"));
    assert_eq!(m.source("out"), Some(&Source::CommandLine));
    // Short options with the value attached, with or without `=`.
    assert_eq!(
        run(&["hide", "a", "b", "-oout.png"]).value("out"),
        Some("out.png")
    );
    assert_eq!(
        run(&["hide", "a", "b", "-o=out.png"]).value("out"),
        Some("out.png")
    );
    // Repeated flags count; the last value of an option wins.
    let m = run(&["-vvv", "hide", "a", "b", "-r", "1", "-r", "2"]);
    assert_eq!(m.count("verbose"), 3);
    assert_eq!(m.values("rate"), ["2"]);
    // Globals before and after the subcommand.
    assert!(run(&["hide", "a", "b", "-v"]).flag("verbose"));
    assert_eq!(
        run(&["--color", "never", "reveal", "p"]).value("color"),
        Some("never")
    );
    // An alias.
    assert_eq!(run(&["encrypt", "a", "b"]).path(), ["hide"]);
    // Many positionals; `--` ends options; `-` and negative numbers are values.
    let m = run(&["reveal", "p.png", "x", "--", "-v", "-", "-3"]);
    assert_eq!(m.values("extra"), ["x", "-v", "-", "-3"]);
    assert!(!m.flag("verbose"));
    assert_eq!(
        run(&["hide", "a", "b", "-r", "-1.5"]).value("rate"),
        Some("-1.5")
    );
}

#[test]
fn defaults_and_where_values_come_from() {
    let m = run(&["hide", "a", "b"]);
    assert_eq!(m.value("rate"), Some("0.15"));
    assert_eq!(m.source("rate"), Some(&Source::Default));
    assert_eq!(m.value("color"), Some("auto"));
    assert!(!m.contains("out") && !m.flag("force"));

    struct From<'a>(&'a [(&'a str, &'a str)], &'a [(&'a str, &'a str)]);
    impl Sources for From<'_> {
        fn env(&self, name: &str) -> Option<String> {
            self.0
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string())
        }
        fn config(&self, key: &str) -> Option<String> {
            self.1
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        }
        fn env_prefix(&self) -> Option<&str> {
            Some("FORGO_DEMO")
        }
    }
    let get =
        |args: &[&str], env, config| match parse_with(&spec(), &words(args), &From(env, config))
            .unwrap()
        {
            Parsed::Run(m) => m,
            _ => panic!(),
        };
    // Config over the default; environment over config; command line over both.
    let m = get(&["hide", "a", "b"], &[], &[("rate", "0.3")]);
    assert_eq!(
        (m.value("rate"), m.source("rate")),
        (Some("0.3"), Some(&Source::Config("rate".into())))
    );
    let m = get(
        &["hide", "a", "b"],
        &[("FORGO_DEMO_RATE", "0.4")],
        &[("rate", "0.3")],
    );
    assert_eq!(
        (m.value("rate"), m.source("rate")),
        (Some("0.4"), Some(&Source::Env("FORGO_DEMO_RATE".into())))
    );
    let m = get(
        &["hide", "a", "b", "-r", "0.5"],
        &[("FORGO_DEMO_RATE", "0.4")],
        &[("rate", "0.3")],
    );
    assert_eq!(m.value("rate"), Some("0.5"));
    // Flags from the environment.
    assert!(get(&["hide", "a", "b"], &[("DEMO_FORCE", "yes")], &[]).flag("force"));
    assert!(!get(&["hide", "a", "b"], &[("DEMO_FORCE", "0")], &[]).flag("force"));
    let e = parse_with(
        &spec(),
        &words(&["hide", "a", "b"]),
        &From(&[("DEMO_FORCE", "maybe")], &[]),
    )
    .unwrap_err();
    assert_eq!(
        e.to_string(),
        "invalid value 'maybe' for '--force' (from $DEMO_FORCE): true or false"
    );
    // Choices are checked whatever the source.
    let e = parse_with(
        &spec(),
        &words(&["hide", "a", "b"]),
        &From(&[], &[("level", "fastest")]),
    )
    .unwrap_err();
    assert_eq!(e.kind(), ErrorKind::InvalidValue);
    assert_eq!(
        e.to_string(),
        "invalid value 'fastest' for '--level' (from config key 'level'): one of fast, best (did you mean 'fast'?)"
    );
}

#[test]
fn help_and_version() {
    assert_eq!(
        parse(&spec(), &words(&["--help"])).unwrap(),
        Parsed::Help(vec![])
    );
    assert_eq!(
        parse(&spec(), &words(&["hide", "-h"])).unwrap(),
        Parsed::Help(vec!["hide".into()])
    );
    // Help wins over mistakes after it is asked for, not before.
    assert_eq!(
        parse(&spec(), &words(&["hide", "--help", "--bogus"])).unwrap(),
        Parsed::Help(vec!["hide".into()])
    );
    assert_eq!(parse(&spec(), &words(&["-V"])).unwrap(), Parsed::Version);
    // --version is the top command's only.
    assert_eq!(fail(&["reveal", "--version"]).0, ErrorKind::UnknownOption);
}

#[test]
fn mistakes_say_what_is_wrong() {
    assert_eq!(
        fail(&["hide", "a", "b", "--froce"]),
        (
            ErrorKind::UnknownOption,
            "unknown option '--froce' (did you mean '--force'?)".into()
        )
    );
    assert_eq!(
        fail(&["hide", "a", "b", "--zzz"]).1,
        "unknown option '--zzz'"
    );
    assert_eq!(fail(&["hide", "a", "b", "-x"]).1, "unknown option '-x'");
    assert_eq!(
        fail(&["hdie"]),
        (
            ErrorKind::UnknownCommand,
            "unknown command 'hdie' (did you mean 'hide'?)".into()
        )
    );
    assert_eq!(
        fail(&[]),
        (
            ErrorKind::MissingCommand,
            "a command is needed: hide, reveal".into()
        )
    );
    assert_eq!(
        fail(&["hide", "a"]),
        (ErrorKind::MissingRequired, "<COVER> is required".into())
    );
    assert_eq!(
        fail(&["hide", "a", "b", "c"]),
        (
            ErrorKind::UnexpectedArgument,
            "unexpected argument 'c'".into()
        )
    );
    assert_eq!(
        fail(&["hide", "a", "b", "-o"]),
        (
            ErrorKind::MissingValue,
            "'--out' needs a value (for one starting with '-', write --out=VALUE)".into()
        )
    );
    assert_eq!(
        fail(&["hide", "a", "b", "-o", "--force"]).0,
        ErrorKind::MissingValue
    );
    assert_eq!(
        fail(&["hide", "a", "b", "--force=yes"]),
        (
            ErrorKind::UnexpectedValue,
            "'--force' is a flag and takes no value".into()
        )
    );
    assert_eq!(
        fail(&["--color", "blue", "reveal", "p"]).1,
        "invalid value 'blue' for '--color': one of auto, always, never"
    );
    // The error knows which command it's in, for the usage line.
    assert_eq!(
        parse(&spec(), &words(&["hide", "a", "b", "--zzz"]))
            .unwrap_err()
            .path(),
        ["hide"]
    );
    // A value that doesn't parse.
    let m = run(&["hide", "a", "b", "-r", "lots"]);
    assert_eq!(
        m.get::<f64>("rate").unwrap_err().to_string(),
        "invalid value 'lots' for '--rate': invalid float literal"
    );
    // Hidden commands run, but aren't suggested.
    assert_eq!(run(&["debug"]).path(), ["debug"]);
    assert_eq!(fail(&["debgu"]).1, "unknown command 'debgu'");
}

/// A parent's own options (not global) can come before its subcommand,
/// and their defaults hold under it.
#[test]
fn a_parents_own_options() {
    use forgo_lib_cli::{Arg, Command, Parsed, parse};
    let cli = Command::new("p")
        .arg(Arg::option("name").default("world"))
        .command(Command::new("wave").arg(Arg::option("speed").default("slow")));
    let Parsed::Run(m) = parse(&cli, &["wave"]).unwrap() else {
        panic!()
    };
    assert_eq!(
        (m.value("name"), m.value("speed")),
        (Some("world"), Some("slow"))
    );
    let Parsed::Run(m) = parse(&cli, &["--name", "you", "wave"]).unwrap() else {
        panic!()
    };
    assert_eq!(m.value("name"), Some("you"));
    // Not after it: it isn't the subcommand's.
    assert!(parse(&cli, &["wave", "--name", "you"]).is_err());
}
