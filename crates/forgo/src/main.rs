//! forgo: the forgo libraries on the command line, and their plugins.
//!
//! ```text
//! forgo highlight [FILE...] [--lang L] [--theme T] [--format F] ...
//! forgo markdown render [FILE] [--commonmark] [--safe]
//! forgo plugin list | info NAME | doctor
//! forgo plugin install NAME [--git URL | --path DIR] | upgrade [NAME...] | remove NAME
//! forgo <plugin> ...                  (runs forgo-<plugin>)
//! ```

#![forbid(unsafe_code)]

mod install;
mod plugins;
mod tools;

use forgo_lib_cli::dirs::Dirs;
use forgo_lib_cli::{App, Arg, Command, Context, Failure, Io};
use std::ffi::OsString;
use std::io::IsTerminal;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// forgo's own commands: a plugin of one of these names is never run.
const BUILT_IN: &[&str] = &["highlight", "markdown", "plugin", "help"];

fn spec(plugins: &[(String, String)]) -> Command {
    let theme = || {
        Arg::option("theme")
            .short('t')
            .value_name("THEME")
            .help("A built-in theme, or a VS Code theme file")
            .default("github-dark-default")
            .config("theme")
    };
    let mut forgo = Command::new("forgo")
        .about("The forgo libraries on the command line, and their plugins")
        .long_about(
            "Highlighting and Markdown, and any program named forgo-<name>, in forgo's bin \
             directory or on PATH, run as 'forgo <name>'. 'forgo plugin list' shows them.",
        )
        .command(
            Command::new("highlight")
                .about("Highlight code (standard input without FILE)")
                .arg(Arg::positional("files").multiple().value_name("FILE"))
                .arg(Arg::flag("list").help("The languages and themes"))
                .arg(
                    Arg::option("lang")
                        .short('l')
                        .value_name("NAME")
                        .help("The language (else from the file's name or first line)"),
                )
                .arg(theme())
                .arg(
                    Arg::option("format")
                        .short('f')
                        .value_name("FORMAT")
                        .choices(["ansi", "html", "inline", "classes", "short", "tokens", "css"])
                        .help("ansi (the default for a terminal), html (inline styles, the default otherwise), classes, short, tokens, css"),
                )
                .arg(
                    Arg::option("colors")
                        .value_name("DEPTH")
                        .choices(["truecolor", "24bit", "256", "16"])
                        .help("truecolor, 256 or 16 (from COLORTERM by default)"),
                )
                .arg(Arg::flag("background").help("Paint the theme's background (ANSI)"))
                .arg(Arg::flag("lines").help("Wrap each line in <span class=\"line\"> (HTML)"))
                .arg(Arg::flag("page").help("A whole HTML page, with the stylesheet it needs"))
                .arg(Arg::flag("no-pre").help("Leave out <pre><code> (HTML)"))
                .example("highlight src/main.rs", "In colour, in a terminal")
                .example("highlight -f classes --page main.rs > page.html", "HTML with its stylesheet"),
        )
        .command(
            Command::new("markdown").about("Markdown").command(
                Command::new("render")
                    .about("Markdown as HTML (standard input without FILE)")
                    .arg(Arg::positional("file").value_name("FILE"))
                    .arg(Arg::flag("highlight").help("Highlight code blocks (inline styles, from --theme)"))
                    .arg(Arg::flag("classes").help("Highlight them with scope classes (--page adds the stylesheet)"))
                    .arg(Arg::flag("page").help("A whole HTML page"))
                    .arg(theme())
                    .arg(Arg::flag("commonmark").help("CommonMark only (GitHub's extensions are on by default)"))
                    .arg(Arg::flag("safe").help("Leave out raw HTML and unsafe links (for text from others)")),
            ),
        )
        .command(
            Command::new("plugin")
                .about("The plugins: programs named forgo-<name>")
                .command(
                    Command::new("list")
                        .about("Each plugin, its version and what it does")
                        .arg(Arg::flag("paths").help("Show where each one is")),
                )
                .command(
                    Command::new("info")
                        .about("A plugin's version, commands and any problems")
                        .arg(Arg::positional("name").required().value_name("NAME")),
                )
                .command(Command::new("doctor").about("Check every plugin: protocol, name, forgo version"))
                .command(
                    Command::new("install")
                        .about("Build a plugin with cargo and put it in forgo's bin directory")
                        .long_about(
                            "Builds forgo-NAME with 'cargo install'. Without --git or --path, NAME is one of \
                             forgo's own plugins, built from forgo's repository at the commit this forgo \
                             was built from. Installing a plugin forgo already has replaces it.",
                        )
                        .arg(Arg::positional("name").required().value_name("NAME"))
                        .arg(Arg::option("git").value_name("URL").help("Build it from this git repository"))
                        .arg(Arg::option("path").value_name("DIR").help("Build it from this directory"))
                        .arg(Arg::option("rev").value_name("COMMIT").help("That commit of the repository"))
                        .arg(Arg::option("tag").value_name("TAG").help("That tag of the repository"))
                        .arg(Arg::option("branch").value_name("BRANCH").help("That branch of the repository"))
                        .arg(
                            Arg::option("package")
                                .value_name("PACKAGE")
                                .help("The package it's in, when there are several"),
                        )
                        .arg(Arg::flag("locked").help("Use the dependencies in its Cargo.lock (always, for forgo's own)"))
                        .example("plugin install pngcrypt", "forgo's own pngcrypt")
                        .example("plugin install mine --path ./forgo-mine", "One of your own"),
                )
                .command(
                    Command::new("upgrade")
                        .about("Build plugins forgo installed again, from where they came from")
                        .arg(Arg::positional("names").multiple().value_name("NAME")),
                )
                .command(
                    Command::new("remove")
                        .about("Remove a plugin forgo installed")
                        .arg(Arg::positional("name").required().value_name("NAME")),
                ),
        );
    for (name, about) in plugins {
        forgo = forgo.command(Command::new(name.clone()).about(about.clone()));
    }
    forgo
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let dirs = Dirs::of("forgo");
    let search = plugins::search_path(dirs.as_ref(), std::env::var_os("PATH"));
    let text = |i: usize| args.get(i).and_then(|a| a.to_str());

    match text(0) {
        // `forgo <plugin> …` is the plugin's.
        Some(first) if !first.starts_with('-') && !BUILT_IN.contains(&first) => {
            if let Some(path) = plugins::find(first, &search) {
                return plugins::run(first, &path, &args[1..]);
            }
        }
        // `forgo help <plugin>` is its help.
        Some("help") if !text(1).is_some_and(|n| BUILT_IN.contains(&n)) => {
            if let Some(name) = text(1)
                && let Some(path) = plugins::find(name, &search)
            {
                return plugins::run(name, &path, &["--help".into()]);
            }
        }
        // Completing a plugin's words is the plugin's job.
        Some("--forgo-complete") => {
            if let Some(code) = complete_plugin(&args, &search) {
                return code;
            }
        }
        _ => {}
    }

    // forgo's own commands, with the plugins it found among them: named
    // only, when completing (that runs on every Tab), and described from
    // their manifests for help.
    let found = plugins::discover(&search);
    let wants_help = args.iter().any(|a| a == "-h" || a == "--help") || text(0) == Some("help");
    let listed: Vec<(String, String)> = found
        .iter()
        .filter(|f| !BUILT_IN.contains(&f.name.as_str()))
        .map(|f| {
            let about = match wants_help {
                true => plugins::manifest(&f.name, &f.path)
                    .map(|m| m.description)
                    .unwrap_or_else(|_| "A plugin".into()),
                false => "A plugin".into(),
            };
            (f.name.clone(), about)
        })
        .collect();
    let app = App::new(spec(&listed), VERSION);
    let Some(mut args) = args
        .into_iter()
        .map(|a| a.into_string().ok())
        .collect::<Option<Vec<String>>>()
    else {
        // forgo_lib_cli says which one, and how.
        return app.run(|cx| main_with(cx, &search));
    };
    // `forgo help` and `forgo help COMMAND` are `--help`'s.
    if args.first().is_some_and(|a| a == "help") {
        args.remove(0);
        args.push("--help".into());
    }
    let env = |k: &str| std::env::var(k).ok();
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let mut io = Io {
        env: &env,
        out: &mut out,
        err: &mut err,
        out_is_terminal: std::io::stdout().is_terminal(),
    };
    ExitCode::from(app.run_with(&args, &mut io, |cx| main_with(cx, &search)))
}

fn main_with(mut cx: Context<'_>, search: &[std::path::PathBuf]) -> Result<(), Failure> {
    let path: Vec<&str> = cx.matches.path().iter().map(String::as_str).collect();
    let out = match path.as_slice() {
        ["highlight"] => tools::highlight(&cx.matches)?,
        ["markdown", "render"] => tools::markdown(&cx.matches)?,
        ["plugin", "list"] => plugins::list(&plugins::discover(search), cx.matches.flag("paths")),
        ["plugin", "info"] => {
            let name = cx.matches.value("name").unwrap_or_default().to_string();
            let found = plugins::discover(search);
            let f = found.iter().find(|f| f.name == name).ok_or_else(|| {
                Failure::error(format!(
                    "no plugin '{name}' ('forgo plugin list' shows them)"
                ))
            })?;
            let mut out = plugins::info(f, VERSION)?;
            if let Some(places) = places(&cx)
                && let Ok(records) = install::records(&places)
                && let Some(r) = records.iter().find(|r| r.name == name)
                && f.path == places.exe(&name)
            {
                out.push_str(&format!("  installed from: {}\n", r.describe()));
            }
            out
        }
        ["plugin", "doctor"] => {
            let (mut report, mut ok) = plugins::doctor(&plugins::discover(search), search, VERSION);
            if let Some(places) = places(&cx) {
                match install::pending(&places) {
                    Ok(None) => {}
                    Ok(Some((job, _))) => {
                        ok = false;
                        report.push_str(&format!(
                            "\nA change to {} stopped part way; the next install, upgrade or \
                             remove finishes or undoes it.\n",
                            job.name()
                        ));
                    }
                    Err(e) => {
                        ok = false;
                        report.push_str(&format!("\n{e}\n"));
                    }
                }
            }
            cx.print(&report)?;
            return if ok { Ok(()) } else { Err(Failure::Exit(1)) };
        }
        ["plugin", "install"] => {
            let record = install::requested(&cx.matches, BUILT_IN, VERSION)?;
            let places = places(&cx).ok_or_else(no_home)?;
            let name = record.name.clone();
            let from = record.describe();
            install::change(
                &places,
                install::Job::Install(record),
                cx.err,
                &mut install::cargo_build,
            )?;
            let exe = places.exe(&name);
            let mut out = format!("Installed forgo-{name} from {from}\n  {}\n", exe.display());
            let found = plugins::Found {
                name: name.clone(),
                path: exe.clone(),
                shadowed: Vec::new(),
            };
            for p in plugins::problems(&found, &plugins::manifest(&name, &exe), VERSION) {
                out.push_str(&format!("  but {p}\n"));
            }
            out
        }
        ["plugin", "upgrade"] => {
            let places = places(&cx).ok_or_else(no_home)?;
            let records = install::records(&places).map_err(Failure::Error)?;
            let names = cx.matches.values("names").to_vec();
            for n in &names {
                if !records.iter().any(|r| &r.name == n) {
                    return Err(Failure::error(format!(
                        "forgo didn't install a plugin '{n}'"
                    )));
                }
            }
            let mut out = String::new();
            for r in records
                .iter()
                .filter(|r| names.is_empty() || names.contains(&r.name))
            {
                match install::upgraded(r, VERSION) {
                    None => out.push_str(&format!("{}: up to date ({})\n", r.name, r.describe())),
                    Some(new) => {
                        let from = new.describe();
                        install::change(
                            &places,
                            install::Job::Install(new),
                            cx.err,
                            &mut install::cargo_build,
                        )?;
                        out.push_str(&format!("{}: built again from {from}\n", r.name));
                    }
                }
            }
            if records.is_empty() {
                out.push_str("forgo hasn't installed any plugins.\n");
            }
            out
        }
        ["plugin", "remove"] => {
            let name = cx.matches.value("name").unwrap_or_default().to_string();
            let places = places(&cx).ok_or_else(no_home)?;
            let recorded = install::records(&places)
                .map_err(Failure::Error)?
                .iter()
                .any(|r| r.name == name);
            if !recorded && !places.exe(&name).exists() {
                return Err(Failure::error(match plugins::find(&name, search) {
                    Some(p) => format!("forgo didn't install {}; remove it yourself", p.display()),
                    None => format!("no plugin '{name}'"),
                }));
            }
            install::change(
                &places,
                install::Job::Remove(name.clone()),
                cx.err,
                &mut install::cargo_build,
            )?;
            format!("Removed forgo-{name}\n")
        }
        // A plugin listed in the spec, but gone by now.
        [name] => {
            return Err(Failure::error(format!(
                "plugin '{name}' is no longer there"
            )));
        }
        _ => unreachable!("the parser requires a command"),
    };
    cx.print(&out)
}

/// Where forgo installs plugins, if it can find the home directory.
fn places(cx: &Context<'_>) -> Option<install::Places> {
    cx.dirs.as_ref().map(install::Places::new)
}

fn no_home() -> Failure {
    Failure::error("can't find the home directory to install plugins in (set FORGO_HOME)")
}

/// Answers `forgo --forgo-complete SHELL -- WORDS` for words past a
/// plugin's name by asking the plugin; `None` to let forgo answer.
fn complete_plugin(args: &[OsString], search: &[std::path::PathBuf]) -> Option<ExitCode> {
    let args: Vec<String> = args
        .iter()
        .map(|a| a.to_str().map(str::to_string))
        .collect::<Option<_>>()?;
    let shell = args.get(1)?;
    let words = match args.get(2).map(String::as_str) {
        Some("--") => &args[3..],
        _ => &args[2..],
    };
    let bash_like = matches!(shell.as_str(), "bash" | "powershell" | "pwsh");
    let (name, words) = plugins::completion_words(words, bash_like)?;
    if BUILT_IN.contains(&name.as_str()) {
        return None;
    }
    let path = plugins::find(&name, search)?;
    let mut question: Vec<&str> = vec!["--forgo-complete", shell, "--"];
    question.extend(words.iter().map(String::as_str));
    // A plugin that can't answer offers nothing, rather than forgo's own.
    let answer = plugins::ask(&name, &path, &question).unwrap_or_default();
    print!("{answer}");
    Some(ExitCode::SUCCESS)
}
