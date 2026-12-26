//! forgo's plugins: programs named `forgo-<name>`, found, run, listed,
//! described, checked and completed.
//!
//! The plugins are copies of the forgo program itself: a real
//! forgo_lib_cli program, answering the protocol, on every system. On
//! Unix, shell scripts stand in for plugins that answer wrongly.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const EXE: &str = std::env::consts::EXE_SUFFIX;

/// A fresh set of directories for one test: forgo's home (whose
/// `data/bin` holds installed plugins) and two directories for `PATH`.
struct World {
    root: PathBuf,
}

impl World {
    fn new(test: &str) -> World {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("forgo-plugins")
            .join(test);
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["home/data/bin", "path1", "path2"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        World { root }
    }

    fn installed(&self) -> PathBuf {
        self.root.join("home/data/bin")
    }

    fn path1(&self) -> PathBuf {
        self.root.join("path1")
    }

    fn path2(&self) -> PathBuf {
        self.root.join("path2")
    }

    /// A copy of forgo as plugin `name` in `dir`.
    fn copy_of_forgo(&self, dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(format!("forgo-{name}{EXE}"));
        std::fs::copy(env!("CARGO_BIN_EXE_forgo"), &path).unwrap();
        path
    }

    fn forgo(&self, args: &[&str]) -> Output {
        let path = std::env::join_paths([self.path1(), self.path2()]).unwrap();
        Command::new(env!("CARGO_BIN_EXE_forgo"))
            .args(args)
            .env("FORGO_HOME", self.root.join("home"))
            .env("PATH", path)
            .env_remove("FORGO_INVOKED_AS")
            .env_remove("FORGO_CONFIG_FILE")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

/// A shell script as plugin `name` in `dir`, printing `manifest` when
/// asked for it.
#[cfg(unix)]
fn script(dir: &Path, name: &str, manifest: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(format!("forgo-{name}"));
    let body = format!(
        "#!/bin/sh\nif [ \"$1\" = --forgo-manifest ]; then\n/bin/cat <<'EOF'\n{manifest}\nEOF\nexit 0\nfi\necho \"$FORGO_INVOKED_AS: $*\"\nexit 3\n"
    );
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
fn manifest(name: &str, protocol: u32, requires: Option<&str>) -> String {
    let requires = requires.map_or(String::new(), |r| format!("requires-forgo = \"{r}\"\n"));
    format!(
        "name = \"{name}\"\nversion = \"1.2.3\"\nprotocol = {protocol}\n{requires}description = \"The {name} plugin\"\n\n[[commands]]\npath = \"\"\nabout = \"The {name} plugin\"\n\n[[commands]]\npath = \"go\"\nabout = \"Go\"\n"
    )
}

#[test]
fn runs_a_plugin_as_forgo_name() {
    let w = World::new("runs");
    w.copy_of_forgo(&w.path1(), "echo");
    let o = w.forgo(&["echo", "--version"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(out(&o), format!("forgo {}\n", env!("CARGO_PKG_VERSION")));
    // Its exit code is forgo's, and its messages say `forgo echo`.
    let o = w.forgo(&["echo", "nope"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        err(&o).starts_with("forgo echo: unknown command 'nope'"),
        "{}",
        err(&o)
    );
}

#[test]
fn installed_plugins_come_before_path_and_hide_it() {
    let w = World::new("order");
    let installed = w.copy_of_forgo(&w.installed(), "dup");
    let on_path = w.copy_of_forgo(&w.path2(), "dup");
    let o = w.forgo(&["plugin", "list", "--paths"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(
        out(&o).contains(&installed.display().to_string()),
        "{}",
        out(&o)
    );
    let o = w.forgo(&["plugin", "doctor"]);
    assert!(
        out(&o).contains(&format!("it hides {}", on_path.display())),
        "{}",
        out(&o)
    );
}

#[test]
fn lists_describes_and_checks_plugins() {
    let w = World::new("list");
    let o = w.forgo(&["plugin", "list"]);
    assert!(o.status.success());
    assert!(out(&o).starts_with("No plugins."), "{}", out(&o));

    w.copy_of_forgo(&w.path1(), "copy");
    let o = w.forgo(&["plugin", "list"]);
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        out(&o).starts_with(&format!("copy  {version}  The forgo libraries")),
        "{}",
        out(&o)
    );
    // A copy of forgo calls itself `forgo`: info and doctor say so.
    let o = w.forgo(&["plugin", "info", "copy"]);
    assert!(o.status.success(), "{}", err(&o));
    let info = out(&o);
    assert!(info.contains(&format!("  version: {version}\n")), "{info}");
    assert!(info.contains("forgo copy highlight"), "{info}");
    assert!(
        info.contains("its manifest names it 'forgo', not 'copy'"),
        "{info}"
    );
    let o = w.forgo(&["plugin", "doctor"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(out(&o).contains("bad  copy\n"), "{}", out(&o));

    let o = w.forgo(&["plugin", "info", "absent"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("no plugin 'absent'"), "{}", err(&o));
}

#[test]
fn help_and_completion_include_plugins() {
    let w = World::new("help");
    w.copy_of_forgo(&w.path1(), "extra");
    let o = w.forgo(&["--help"]);
    assert!(out(&o).contains("  extra "), "{}", out(&o));
    // `forgo help extra` is the plugin's own help.
    let o = w.forgo(&["help", "extra"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("Usage: forgo extra"), "{}", out(&o));
    // Its name completes among forgo's commands…
    let o = w.forgo(&["--forgo-complete", "zsh", "--", "forgo", "ex"]);
    assert!(out(&o).contains("extra"), "{}", out(&o));
    // …and what follows it, the plugin completes.
    let o = w.forgo(&["--forgo-complete", "zsh", "--", "forgo", "extra", "high"]);
    assert!(out(&o).contains("highlight"), "{}", out(&o));
    let o = w.forgo(&["--forgo-complete", "bash", "--", "forgo extra mark"]);
    assert!(out(&o).contains("markdown"), "{}", out(&o));
}

#[test]
fn forgos_own_commands_are_never_a_plugins() {
    let w = World::new("builtin");
    w.copy_of_forgo(&w.path1(), "highlight");
    w.copy_of_forgo(&w.path1(), "help");
    let o = w.forgo(&["highlight", "--list"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).starts_with("Languages"), "{}", out(&o));
    let o = w.forgo(&["help"]);
    assert!(out(&o).starts_with("The forgo libraries"), "{}", out(&o));
}

#[test]
fn names_that_arent_plugins_names() {
    let w = World::new("names");
    for file in ["forgo-Upper", "forgo-", "forgo_under", "forgo-a.b"] {
        std::fs::copy(
            env!("CARGO_BIN_EXE_forgo"),
            w.path1().join(format!("{file}{EXE}")),
        )
        .unwrap();
    }
    let o = w.forgo(&["plugin", "list"]);
    assert!(out(&o).starts_with("No plugins."), "{}", out(&o));
}

#[cfg(unix)]
#[test]
fn problems_with_a_plugins_manifest() {
    let w = World::new("problems");
    script(&w.path1(), "fine", &manifest("fine", 1, Some(">=0.0.0")));
    script(&w.path1(), "future", &manifest("future", 2, None));
    script(&w.path1(), "needy", &manifest("needy", 1, Some("^9")));
    script(&w.path1(), "garbled", "this isn't toml [");
    let o = w.forgo(&["plugin", "doctor"]);
    assert_eq!(o.status.code(), Some(1));
    let report = out(&o);
    assert!(report.contains("ok   fine 1.2.3\n"), "{report}");
    assert!(
        report.contains("it speaks protocol 2, and this forgo protocol 1"),
        "{report}"
    );
    assert!(
        report.contains("it needs forgo ^9, and this is forgo"),
        "{report}"
    );
    assert!(
        report.contains("bad  garbled\n       its manifest:"),
        "{report}"
    );
    // Running one needs no manifest: it is run as it is.
    let o = w.forgo(&["future", "a", "b"]);
    assert_eq!(o.status.code(), Some(3));
    assert_eq!(out(&o), "forgo future: a b\n");
}

#[cfg(unix)]
#[test]
fn files_that_cant_run_arent_plugins() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new("unrunnable");
    let path = script(&w.path1(), "off", &manifest("off", 1, None));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::create_dir(w.path1().join("forgo-dir")).unwrap();
    let o = w.forgo(&["plugin", "list"]);
    assert!(out(&o).starts_with("No plugins."), "{}", out(&o));
    assert_eq!(w.forgo(&["off"]).status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn a_plugin_that_never_answers_is_given_up_on() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new("hang");
    let path = w.path1().join("forgo-hang");
    std::fs::write(&path, "#!/bin/sh\nwhile :; do :; done\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let start = std::time::Instant::now();
    let o = w.forgo(&["plugin", "doctor"]);
    assert!(start.elapsed().as_secs() < 30);
    assert!(
        out(&o).contains("didn't answer --forgo-manifest within 5 seconds"),
        "{}",
        out(&o)
    );
}
