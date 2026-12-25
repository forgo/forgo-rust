//! The helpers around parsing: directories, the config file, colour,
//! secrets, progress and prompts.

use forgo_lib_cli::config::Config;
use forgo_lib_cli::dirs::{Dirs, Os};
use forgo_lib_cli::flow::{Script, confirm};
use forgo_lib_cli::progress::Progress;
use forgo_lib_cli::{secret, term};
use std::path::PathBuf;
use std::time::Duration;

fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
    move |k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.into())
}

fn dirs(os: Os, vars: &[(&str, &str)]) -> Option<(String, String, String)> {
    let d = Dirs::from_env("forgo", os, env(vars))?;
    let s = |p: PathBuf| p.to_string_lossy().replace('\\', "/");
    Some((s(d.config), s(d.data), s(d.cache)))
}

fn triple(c: &str, d: &str, k: &str) -> Option<(String, String, String)> {
    Some((c.into(), d.into(), k.into()))
}

#[test]
fn directories_on_each_system() {
    let home = [("HOME", "/home/a")];
    assert_eq!(
        dirs(Os::Unix, &home),
        triple(
            "/home/a/.config/forgo",
            "/home/a/.local/share/forgo",
            "/home/a/.cache/forgo"
        )
    );
    assert_eq!(
        dirs(Os::MacOs, &home),
        triple(
            "/home/a/.config/forgo",
            "/home/a/.local/share/forgo",
            "/home/a/Library/Caches/forgo"
        )
    );
    // XDG variables count only if absolute.
    let xdg = [
        ("HOME", "/home/a"),
        ("XDG_CONFIG_HOME", "/etc/x"),
        ("XDG_DATA_HOME", "relative"),
        ("XDG_CACHE_HOME", ""),
    ];
    assert_eq!(
        dirs(Os::Unix, &xdg),
        triple(
            "/etc/x/forgo",
            "/home/a/.local/share/forgo",
            "/home/a/.cache/forgo"
        )
    );
    // FORGO_HOME holds all three.
    let own = [("HOME", "/home/a"), ("FORGO_HOME", "/opt/forgo")];
    assert_eq!(
        dirs(Os::Unix, &own),
        triple("/opt/forgo/config", "/opt/forgo/data", "/opt/forgo/cache")
    );
    let win = [
        ("APPDATA", "C:/Users/a/AppData/Roaming"),
        ("LOCALAPPDATA", "C:/Users/a/AppData/Local"),
    ];
    assert_eq!(
        dirs(Os::Windows, &win),
        triple(
            "C:/Users/a/AppData/Roaming/forgo",
            "C:/Users/a/AppData/Local/forgo",
            "C:/Users/a/AppData/Local/forgo/cache"
        )
    );
    // No home: no directories.
    assert_eq!(dirs(Os::Unix, &[]), None);
    assert_eq!(dirs(Os::Windows, &win[..1]), None);
}

#[test]
fn config_edits_keep_the_layout() {
    let text = "# forgo's settings\n\n[forgo]\ncolor = \"auto\" # or always, never\n\n[plugins.demo]\nrate = 0.4\n";
    let mut c = Config::parse(text).unwrap();
    assert_eq!(c.get("forgo.color").as_deref(), Some("auto"));
    assert_eq!(
        c.get_in(&["plugins", "demo"], "rate").as_deref(),
        Some("0.4")
    );
    assert_eq!(c.get("plugins.demo"), None, "a table isn't a setting");
    assert_eq!(c.get("plugins.other.rate"), None);
    c.set("plugins.demo.rate", "0.2").unwrap();
    c.set("plugins.demo.force", "true").unwrap();
    c.set("plugins.demo.tries", "3").unwrap();
    c.set("plugins.demo.name", "inf").unwrap();
    assert_eq!(
        c.entries(),
        [
            ("forgo.color".to_string(), "auto".to_string()),
            ("plugins.demo.rate".into(), "0.2".into()),
            ("plugins.demo.force".into(), "true".into()),
            ("plugins.demo.tries".into(), "3".into()),
            ("plugins.demo.name".into(), "inf".into()),
        ]
    );
    let out = c.to_string();
    assert!(
        out.starts_with("# forgo's settings\n\n[forgo]\ncolor = \"auto\" # or always, never\n"),
        "{out}"
    );
    assert!(out.contains("rate = 0.2\n"), "{out}");
    assert!(
        out.contains("force = true\n")
            && out.contains("tries = 3\n")
            && out.contains("name = \"inf\"\n"),
        "{out}"
    );
    assert!(c.remove("plugins.demo.tries").unwrap());
    assert!(!c.remove("plugins.demo.tries").unwrap());
    assert!(Config::parse("a = ").is_err());
}

#[test]
fn config_files_load_and_save() {
    let dir = std::env::temp_dir().join(format!("forgo-cli-support-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("nested/config.toml");
    // Missing: empty, and saving makes it.
    let mut c = Config::load(&path).unwrap();
    assert!(c.entries().is_empty());
    assert_eq!(c.path(), Some(path.as_path()));
    c.set("forgo.color", "never").unwrap();
    c.save().unwrap();
    assert_eq!(
        Config::load(&path).unwrap().get("forgo.color").as_deref(),
        Some("never")
    );
    assert!(!path.with_extension("toml.tmp").exists());
    // Unreadable as TOML: the error names the file.
    std::fs::write(&path, "[forgo\n").unwrap();
    let e = Config::load(&path).unwrap_err();
    assert!(e.starts_with(&path.display().to_string()), "{e}");
    assert!(Config::empty().save().is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn colour_follows_the_usual_variables() {
    let c = |tty, vars: &[(&str, &str)]| {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        term::color(tty, move |k| {
            vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
        })
    };
    assert!(c(true, &[]));
    assert!(!c(false, &[]));
    assert!(!c(true, &[("NO_COLOR", "1")]));
    assert!(
        c(true, &[("NO_COLOR", "")]),
        "an empty NO_COLOR doesn't count"
    );
    assert!(c(false, &[("CLICOLOR_FORCE", "1")]));
    assert!(!c(true, &[("TERM", "dumb")]));
    assert!(c(false, &[("FORGO_COLOR", "always"), ("NO_COLOR", "1")]));
    assert!(!c(
        true,
        &[("FORGO_COLOR", "never"), ("CLICOLOR_FORCE", "1")]
    ));
    assert_eq!(term::Paint(false).red("x"), "x");
    assert_eq!(term::Paint(true).bold("x"), "\x1b[1mx\x1b[0m");
}

#[test]
fn secrets_come_from_a_pipe() {
    let read = |bytes: &[u8], tty| secret::read(bytes, tty, "the key").map(|s| s.expose().to_vec());
    assert_eq!(read(b"hunter2\n", false).unwrap(), b"hunter2");
    assert_eq!(read(b"hunter2\r\n", false).unwrap(), b"hunter2");
    assert_eq!(
        read(b"two\n\n", false).unwrap(),
        b"two\n",
        "only one newline is the terminal's"
    );
    assert_eq!(read(b"\xff\x00raw", false).unwrap(), b"\xff\x00raw");
    assert!(
        read(b"hunter2", true)
            .unwrap_err()
            .starts_with("the key is read from standard input, not typed")
    );
    assert!(read(b"\n", false).is_err());
    assert!(read(b"", false).is_err());
    assert!(read(&vec![b'k'; secret::MAX + 1], false).is_err());
    assert_eq!(
        read(&vec![b'k'; secret::MAX], false).unwrap().len(),
        secret::MAX
    );
    let s = secret::read(&b"hunter2"[..], false, "the key").unwrap();
    assert_eq!(format!("{s:?}"), "Secret(..)");
    assert_eq!(s.as_str(), Ok("hunter2"));
}

#[test]
fn progress_draws_one_line() {
    let mut out = Vec::new();
    let mut p = Progress::new(&mut out, "Encoding", Some(4), true).every(Duration::ZERO);
    p.add(1);
    p.set(4);
    p.finish();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "\r\x1b[KEncoding [#####...............]  25% 1/4\r\x1b[KEncoding [####################] 100% 4/4\r\x1b[K"
    );
    // Without a total, a count; dropped, it clears too.
    let mut out = Vec::new();
    {
        let mut p = Progress::new(&mut out, "Read", None, true);
        p.add(10);
    }
    assert_eq!(String::from_utf8(out).unwrap(), "\r\x1b[KRead 10\r\x1b[K");
    // Off: nothing at all.
    let mut out = Vec::new();
    let mut p = Progress::new(&mut out, "Read", Some(1), false);
    p.set(1);
    p.finish();
    assert!(out.is_empty());
}

#[test]
fn confirming() {
    let ask = |answers: &[&str], default| {
        let mut t = Script::new(answers.iter().copied());
        (
            confirm(&mut t, "Overwrite?", default).unwrap(),
            t.transcript,
        )
    };
    assert_eq!(ask(&["y"], false), (true, "Overwrite? [y/N] y\n".into()));
    assert_eq!(ask(&["NO"], true), (false, "Overwrite? [Y/n] NO\n".into()));
    assert!(ask(&[""], true).0);
    assert_eq!(ask(&[], false), (false, "Overwrite? [y/N] <end>\n".into()));
    assert_eq!(
        ask(&["maybe", "later", " yes "], false),
        (
            true,
            "Overwrite? [y/N] maybe\nPlease answer y or n.\nOverwrite? [y/N] later\nPlease answer y or n.\nOverwrite? [y/N]  yes \n"
                .into()
        )
    );
}
