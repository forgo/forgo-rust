//! Records the commit forgo is built from as `FORGO_COMMIT`, so `forgo
//! plugin install` can build this repository's plugins from the same
//! commit. Built from anything but this repository's own checkout (or a
//! package of it), there's no commit, and forgo uses its version's tag.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    println!("cargo:rerun-if-changed=build.rs");
    // A package (crates.io, `cargo package`) says what it was made from.
    let vcs = dir.join(".cargo_vcs_info.json");
    if let Ok(text) = std::fs::read_to_string(&vcs) {
        println!("cargo:rerun-if-changed=.cargo_vcs_info.json");
        if let Some(sha) = sha1(&text) {
            println!("cargo:rustc-env=FORGO_COMMIT={sha}");
        }
        return;
    }
    if let Some(sha) = git_commit(&dir) {
        println!("cargo:rustc-env=FORGO_COMMIT={sha}");
    }
}

/// The `"sha1": "…"` in `.cargo_vcs_info.json`.
fn sha1(text: &str) -> Option<&str> {
    let rest = &text[text.find("\"sha1\"")? + 6..];
    let rest = &rest[rest.find('"')? + 1..];
    let sha = &rest[..rest.find('"')?];
    is_commit(sha).then_some(sha)
}

fn is_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// HEAD's commit, if `dir` is `crates/forgo` in a git checkout of this
/// repository (not some other repository it was copied into), watching
/// the files that change when HEAD moves.
fn git_commit(dir: &Path) -> Option<String> {
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8(out.stdout).ok())
            .flatten()
            .map(|s| s.trim().to_string())
    };
    let top = PathBuf::from(git(&["rev-parse", "--show-toplevel"])?);
    let here = std::fs::canonicalize(dir).ok()?;
    if std::fs::canonicalize(top.join("crates/forgo")).ok()? != here {
        return None;
    }
    let mut watch = vec![git(&["rev-parse", "--git-path", "HEAD"])?];
    if let Some(name) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watch.push(git(&["rev-parse", "--git-path", &name])?);
    }
    watch.push(git(&["rev-parse", "--git-path", "packed-refs"])?);
    for path in watch {
        let path = dir.join(path);
        // Watching a file that doesn't exist would rebuild every time.
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    git(&["rev-parse", "HEAD"]).filter(|s| is_commit(s))
}
