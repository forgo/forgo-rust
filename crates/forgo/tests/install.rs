//! `forgo plugin install`, `upgrade` and `remove`, with a stand-in for
//! cargo (a shell script, so Unix only: the steps themselves, and
//! recovery from each, are tested everywhere in `src/install.rs`). The
//! stand-in notes how it was run and "builds" a copy of forgo, a real
//! plugin.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

struct World {
    root: PathBuf,
}

impl World {
    fn new(test: &str) -> World {
        use std::os::unix::fs::PermissionsExt;
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("forgo-install")
            .join(test);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("home")).unwrap();
        std::fs::create_dir_all(root.join("path")).unwrap();
        let cargo = root.join("cargo");
        std::fs::write(
            &cargo,
            "#!/bin/sh\n\
             echo \"$*\" >> \"$FAKE_LOG\"\n\
             root=; bin=\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in\n\
                 --root) root=\"$2\"; shift;;\n\
                 --bin) bin=\"$2\"; shift;;\n\
               esac\n\
               shift\n\
             done\n\
             [ \"${FAKE_STATUS:-0}\" = 0 ] || exit \"$FAKE_STATUS\"\n\
             /bin/mkdir -p \"$root/bin\" && /bin/cp \"$FAKE_PROGRAM\" \"$root/bin/$bin\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        World { root }
    }

    fn exe(&self, name: &str) -> PathBuf {
        self.root.join(format!("home/data/bin/forgo-{name}"))
    }

    fn work(&self) -> PathBuf {
        self.root.join("home/data/plugins")
    }

    fn installed(&self) -> String {
        std::fs::read_to_string(self.work().join("installed.toml")).unwrap_or_default()
    }

    /// Each time cargo was run: its arguments.
    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn forgo_with(&self, args: &[&str], status: u8) -> Output {
        Command::new(env!("CARGO_BIN_EXE_forgo"))
            .args(args)
            .env("FORGO_HOME", self.root.join("home"))
            .env("PATH", self.root.join("path"))
            .env("CARGO", self.root.join("cargo"))
            .env("FAKE_LOG", self.root.join("log"))
            .env("FAKE_PROGRAM", env!("CARGO_BIN_EXE_forgo"))
            .env("FAKE_STATUS", status.to_string())
            .env_remove("FORGO_INVOKED_AS")
            .env_remove("FORGO_CONFIG_FILE")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn forgo(&self, args: &[&str]) -> Output {
        self.forgo_with(args, 0)
    }
}

fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

/// The revision forgo's own plugins are built at: forgo's commit, else
/// its version's tag.
fn forgo_rev() -> String {
    match option_env!("FORGO_COMMIT") {
        Some(c) => format!("--rev {c}"),
        None => format!("--tag forgo@{}", env!("CARGO_PKG_VERSION")),
    }
}

#[test]
fn forgos_own_plugins_build_at_forgos_commit() {
    let w = World::new("own");
    let o = w.forgo(&["plugin", "install", "pngcrypt"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(
        out(&o).starts_with("Installed forgo-pngcrypt from "),
        "{}",
        out(&o)
    );
    let log = w.log();
    assert_eq!(log.len(), 1);
    for part in [
        format!("--git {REPOSITORY} {}", forgo_rev()),
        "--bin forgo-pngcrypt".into(),
        "--locked forgo_pngcrypt".into(),
    ] {
        assert!(log[0].contains(&part), "{part} not in {}", log[0]);
    }
    assert!(w.exe("pngcrypt").is_file());
    assert!(
        w.installed()
            .contains("[plugins.pngcrypt]\nsource = \"forgo\"")
    );
    // It's a plugin now, run from where forgo put it.
    let o = w.forgo(&["plugin", "info", "pngcrypt"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(
        out(&o).contains(&format!("installed from: {REPOSITORY} at ")),
        "{}",
        out(&o)
    );
    // Already at forgo's commit: nothing to build.
    let o = w.forgo(&["plugin", "upgrade"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).starts_with("pngcrypt: up to date"), "{}", out(&o));
    assert_eq!(w.log().len(), 1);
    // Nothing left lying around.
    let left: Vec<_> = std::fs::read_dir(w.work())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["installed.toml"]);
}

#[test]
fn other_plugins_from_git_or_a_directory() {
    let w = World::new("others");
    let o = w.forgo(&[
        "plugin",
        "install",
        "mine",
        "--git",
        "https://example.com/mine.git",
        "--branch",
        "dev",
    ]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(w.log()[0].contains("--git https://example.com/mine.git --branch dev"));
    assert!(!w.log()[0].contains("--locked"));
    let dir = w.root.join("path");
    let o = w.forgo(&[
        "plugin",
        "install",
        "local",
        "--path",
        dir.to_str().unwrap(),
        "--locked",
    ]);
    assert!(o.status.success(), "{}", err(&o));
    let canonical = std::fs::canonicalize(&dir).unwrap();
    assert!(w.log()[1].contains(&format!("--path {} --locked", canonical.display())));
    // A branch, or a directory, can change: upgrading builds them again,
    // the same way.
    let o = w.forgo(&["plugin", "upgrade"]);
    assert!(o.status.success(), "{}", err(&o));
    let log = w.log();
    assert_eq!(log.len(), 4);
    assert!(
        log[2].contains("--path") && log[2].contains("--locked"),
        "{}",
        log[2]
    );
    assert!(log[3].contains("--branch dev"), "{}", log[3]);
    // Pinned to a commit: not.
    let o = w.forgo(&[
        "plugin",
        "install",
        "mine",
        "--git",
        "https://example.com/mine.git",
        "--rev",
        "abc",
    ]);
    assert!(o.status.success(), "{}", err(&o));
    let o = w.forgo(&["plugin", "upgrade", "mine"]);
    assert!(out(&o).starts_with("mine: up to date"), "{}", out(&o));
    assert_eq!(w.log().len(), 5);
}

#[test]
fn a_failed_build_changes_nothing() {
    let w = World::new("fails");
    let o = w.forgo(&["plugin", "install", "pngcrypt"]);
    assert!(o.status.success(), "{}", err(&o));
    let before = std::fs::read(w.exe("pngcrypt")).unwrap();
    let o = w.forgo_with(&["plugin", "install", "pngcrypt", "--rev", "bad"], 101);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("couldn't install pngcrypt, so nothing changed"),
        "{}",
        err(&o)
    );
    assert_eq!(std::fs::read(w.exe("pngcrypt")).unwrap(), before);
    assert!(!w.installed().contains("bad"));
    assert!(!w.work().join("journal.toml").exists());
}

#[test]
fn removes_only_what_forgo_installed() {
    let w = World::new("remove");
    assert!(w.forgo(&["plugin", "install", "pngcrypt"]).status.success());
    let o = w.forgo(&["plugin", "remove", "pngcrypt"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(!w.exe("pngcrypt").exists());
    assert!(!w.installed().contains("pngcrypt"));
    let o = w.forgo(&["plugin", "remove", "pngcrypt"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("no plugin 'pngcrypt'"), "{}", err(&o));
    // One on PATH is the user's own.
    std::fs::copy(
        env!("CARGO_BIN_EXE_forgo"),
        w.root.join("path/forgo-theirs"),
    )
    .unwrap();
    let o = w.forgo(&["plugin", "remove", "theirs"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("forgo didn't install"), "{}", err(&o));
    assert!(w.root.join("path/forgo-theirs").exists());
}

#[test]
fn asking_wrongly() {
    let w = World::new("usage");
    let usage = |args: &[&str], says: &str| {
        let o = w.forgo(args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", err(&o));
        assert!(err(&o).contains(says), "{args:?}: {}", err(&o));
    };
    usage(
        &["plugin", "install", "x", "--git", "u", "--path", "."],
        "not both",
    );
    usage(
        &[
            "plugin", "install", "x", "--git", "u", "--rev", "a", "--tag", "b",
        ],
        "one of",
    );
    usage(
        &["plugin", "install", "x", "--path", ".", "--tag", "b"],
        "for git sources",
    );
    usage(&["plugin", "install", "help"], "forgo's own commands");
    usage(&["plugin", "install", "Bad"], "can't be a plugin's name");
    let o = w.forgo(&["plugin", "install", "nonesuch"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("isn't one of forgo's own plugins"),
        "{}",
        err(&o)
    );
    let o = w.forgo(&["plugin", "upgrade", "nonesuch"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(w.log().is_empty());
}

#[test]
fn an_interrupted_install_is_reported_then_finished() {
    let w = World::new("interrupted");
    // As a crash leaves it: built, and the swap begun.
    let staged = w.work().join("staging/pngcrypt/bin");
    std::fs::create_dir_all(&staged).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_forgo"), staged.join("forgo-pngcrypt")).unwrap();
    std::fs::write(
        w.work().join("journal.toml"),
        "step = \"swap\"\nop = \"install\"\nname = \"pngcrypt\"\n\n[plugin]\nsource = \"path\"\npath = \"/x\"\n",
    )
    .unwrap();
    let o = w.forgo(&["plugin", "doctor"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        out(&o).contains("A change to pngcrypt stopped part way"),
        "{}",
        out(&o)
    );
    // The next change finishes it first.
    let o = w.forgo(&["plugin", "install", "pngcrypt"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(
        err(&o).contains("finished the interrupted install of pngcrypt"),
        "{}",
        err(&o)
    );
    // (doctor still minds that the stand-in's manifest names it forgo.)
    let o = w.forgo(&["plugin", "doctor"]);
    assert!(!out(&o).contains("stopped part way"), "{}", out(&o));
    assert!(!w.work().join("journal.toml").exists());
}
