//! The program itself, run as a user runs it: the key piped in, files on
//! disk, messages and exit codes.

#[allow(dead_code)]
#[path = "../../forgo_lib_stego/tests/camera/mod.rs"]
mod camera;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Out {
    code: i32,
    out: Vec<u8>,
    err: String,
}

/// Runs the program in `dir` with `stdin` piped in.
fn run(dir: &Path, args: &[&str], stdin: &[u8]) -> Out {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forgo-pngcrypt"))
        .args(args)
        .current_dir(dir)
        .env_remove("FORGO_INVOKED_AS")
        .env("FORGO_HOME", dir.join("home"))
        .env_remove("FORGO_CONFIG_FILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The program may exit without reading it.
    let _ = child.stdin.take().unwrap().write_all(stdin);
    let o = child.wait_with_output().unwrap();
    Out {
        code: o.status.code().unwrap(),
        out: o.stdout,
        err: String::from_utf8(o.stderr).unwrap(),
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("forgo-pngcrypt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cover(dir: &Path) {
    let file = forgo_lib_png::encode(&camera::photo(1), &forgo_lib_png::Options::new()).unwrap();
    std::fs::write(dir.join("cat.png"), file).unwrap();
}

#[test]
fn hide_and_get_back() {
    let dir = temp("roundtrip");
    cover(&dir);
    std::fs::write(dir.join("notes.txt"), "meet at noon\n").unwrap();
    let key = run(&dir, &["keygen"], b"");
    assert_eq!(key.code, 0, "{}", key.err);
    let key = key.out;
    assert_eq!(key.len(), 65);
    assert!(key[..64].iter().all(u8::is_ascii_hexdigit));

    let r = run(&dir, &["encrypt", "notes.txt", "cat.png", "out.png"], &key);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.starts_with("Hid 13 bytes"), "{}", r.err);
    // Its stored name, in the current directory: refused while it exists.
    let r = run(&dir, &["decrypt", "out.png"], &key);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .contains("notes.txt exists (--overwrite to replace it)"),
        "{}",
        r.err
    );
    std::fs::remove_file(dir.join("notes.txt")).unwrap();
    let r = run(&dir, &["reveal", "out.png"], &key);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        std::fs::read_to_string(dir.join("notes.txt")).unwrap(),
        "meet at noon\n"
    );
    // Elsewhere, or to standard output.
    let r = run(&dir, &["decrypt", "out.png", "copy.txt"], &key);
    assert_eq!(
        (r.code, std::fs::read(dir.join("copy.txt")).unwrap()),
        (0, b"meet at noon\n".to_vec())
    );
    let r = run(&dir, &["decrypt", "out.png", "-"], &key);
    assert_eq!((r.code, r.out), (0, b"meet at noon\n".to_vec()));
    // No temporary files left behind.
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(!names.iter().any(|n| n.ends_with(".tmp")), "{names:?}");

    // Without its name, OUT is needed.
    let r = run(
        &dir,
        &["hide", "--no-name", "copy.txt", "cat.png", "anon.png"],
        &key,
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let r = run(&dir, &["decrypt", "anon.png"], &key);
    assert_eq!(r.code, 2);
    assert!(
        r.err
            .starts_with("forgo-pngcrypt: no name was stored with the file: give OUT"),
        "{}",
        r.err
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mistakes() {
    let dir = temp("mistakes");
    cover(&dir);
    std::fs::write(dir.join("f"), "x").unwrap();
    let key = run(&dir, &["keygen"], b"").out;

    let r = run(
        &dir,
        &["encrypt", "f", "cat.png", "out.png"],
        b"not a key\n",
    );
    assert_eq!(r.code, 1);
    assert!(r.err.contains("the key isn't 64 hex digits"), "{}", r.err);
    let r = run(&dir, &["encrypt", "f", "cat.png", "out.png"], b"");
    assert_eq!(r.code, 1);
    assert!(r.err.contains("the key"), "{}", r.err);

    let r = run(&dir, &["encrypt", "f", "cat.png", "cat.png"], &key);
    assert_eq!(r.code, 2);
    assert!(r.err.contains("OUT can't be the cover"), "{}", r.err);

    assert_eq!(
        run(&dir, &["encrypt", "f", "cat.png", "out.png"], &key).code,
        0
    );
    let r = run(&dir, &["encrypt", "f", "cat.png", "out.png"], &key);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("out.png exists"), "{}", r.err);
    assert_eq!(
        run(
            &dir,
            &["encrypt", "--overwrite", "f", "cat.png", "out.png"],
            &key
        )
        .code,
        0
    );

    let other = run(&dir, &["keygen"], b"").out;
    let r = run(&dir, &["decrypt", "out.png", "-"], &other);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "forgo-pngcrypt: out.png: nothing is hidden in it for this key\n"
    );

    let r = run(&dir, &["encrypt", "f", "missing.png", "o.png"], &key);
    assert_eq!(r.code, 1);
    assert!(
        r.err.starts_with("forgo-pngcrypt: missing.png: "),
        "{}",
        r.err
    );
    let r = run(
        &dir,
        &["encrypt", "-r", "0.6", "f", "cat.png", "o.png"],
        &key,
    );
    assert_eq!(r.code, 1);
    assert!(r.err.contains("likely to be detected"), "{}", r.err);
    let r = run(
        &dir,
        &["encrypt", "-r", "lots", "f", "cat.png", "o.png"],
        &key,
    );
    assert_eq!(r.code, 2, "{}", r.err);
    assert!(
        r.err
            .starts_with("forgo-pngcrypt: invalid value 'lots' for '--rate'"),
        "{}",
        r.err
    );
    let r = run(&dir, &["encrpyt"], b"");
    assert_eq!(r.code, 2);
    assert!(r.err.contains("did you mean 'encrypt'?"), "{}", r.err);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn capacity_analyze_and_the_plugin_protocol() {
    let dir = temp("info");
    cover(&dir);
    let r = run(&dir, &["capacity", "cat.png"], b"");
    let text = String::from_utf8(r.out).unwrap();
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        text.starts_with("cat.png: 512×384, 196608 pixels\nAt 0.15 bits per pixel: 3614 bytes"),
        "{text}"
    );
    assert!(text.contains("A good cover"), "{text}");
    let r = run(&dir, &["analyze", "cat.png"], b"");
    let text = String::from_utf8(r.out).unwrap();
    assert!(
        text.contains("Chi-square:") && text.contains("Sample pairs:"),
        "{text}"
    );

    let r = run(&dir, &["--forgo-manifest"], b"");
    let manifest =
        forgo_lib_cli::manifest::Manifest::parse(std::str::from_utf8(&r.out).unwrap()).unwrap();
    assert_eq!(manifest.name, "pngcrypt");
    assert_eq!(manifest.requires_forgo.as_deref(), Some("^0.1"));
    let commands: Vec<&str> = manifest
        .commands
        .iter()
        .map(|(c, _)| c.as_str())
        .filter(|c| !c.is_empty())
        .collect();
    assert_eq!(
        commands,
        ["encrypt", "decrypt", "capacity", "analyze", "keygen"]
    );
    let r = run(&dir, &["--help"], b"");
    assert!(
        String::from_utf8(r.out)
            .unwrap()
            .contains("Usage: forgo-pngcrypt [OPTIONS] <COMMAND>")
    );
    // The rate from forgo's config file.
    std::fs::create_dir_all(dir.join("home/config")).unwrap();
    std::fs::write(
        dir.join("home/config/config.toml"),
        "[plugins.pngcrypt]\nrate = 0.05\n",
    )
    .unwrap();
    let r = run(&dir, &["capacity", "cat.png"], b"");
    assert!(
        String::from_utf8(r.out)
            .unwrap()
            .contains("At 0.05 bits per pixel: "),
        "{}",
        r.err
    );
    let _ = std::fs::remove_dir_all(&dir);
}
