//! Compile time and binary size: the same small program built against each
//! crate, from a clean target directory each time.
//!
//! Each probe is a standalone package (its own `[workspace]`) written under
//! the bench crate's `target/probes/`, with the bench crate's lockfile, so
//! it builds the exact versions the benchmarks use. A probe with no
//! dependencies is the baseline that sizes are measured from.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// One program to build.
pub struct Probe {
    /// Directory name.
    pub id: String,
    /// The crate, as shown in the report.
    pub name: String,
    /// The `[dependencies]` lines.
    pub dependencies: String,
    /// `src/main.rs`: read the file named by the first argument, parse it,
    /// read every value, print a checksum.
    pub main: String,
}

const PROFILES: &str = r#"
# Binary size: what a size-conscious release build gives.
[profile.size]
inherits = "release"
strip = true
lto = "fat"
codegen-units = 1

[profile.size-z]
inherits = "size"
opt-level = "z"
"#;

/// Writes the probe's package under `root`, with `lockfile`, and trims the
/// lockfile to what it uses (offline, keeping the locked versions).
pub fn prepare(root: &Path, probe: &Probe, lockfile: &Path) -> Result<PathBuf, String> {
    let dir = root.join(&probe.id);
    std::fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;
    let manifest = format!(
        "[package]\nname = \"probe\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n[workspace]\n\n[dependencies]\n{}\n{PROFILES}",
        probe.dependencies
    );
    std::fs::write(dir.join("Cargo.toml"), manifest).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("src/main.rs"), &probe.main).map_err(|e| e.to_string())?;
    std::fs::copy(lockfile, dir.join("Cargo.lock")).map_err(|e| e.to_string())?;
    let out = cargo(
        &dir,
        &["metadata", "--offline", "--format-version", "1"],
        None,
    )?;
    if !out.0 {
        return Err(format!("{}: cargo metadata failed: {}", probe.id, out.1));
    }
    Ok(dir)
}

/// Runs cargo in `dir`, with an optional target directory; returns
/// (success, the tail of stderr).
fn cargo(dir: &Path, args: &[&str], target: Option<&Path>) -> Result<(bool, String), String> {
    let mut c = Command::new("cargo");
    c.args(args)
        .current_dir(dir)
        .env("CARGO_INCREMENTAL", "0")
        .env_remove("RUSTC_WRAPPER")
        .env_remove("CARGO_BUILD_RUSTC_WRAPPER")
        .env_remove("RUSTFLAGS");
    if let Some(t) = target {
        c.env("CARGO_TARGET_DIR", t);
    }
    let out = c.output().map_err(|e| format!("cargo: {e}"))?;
    let err = String::from_utf8_lossy(&out.stderr);
    let tail: Vec<&str> = err.lines().rev().take(4).collect();
    Ok((
        out.status.success(),
        tail.into_iter().rev().collect::<Vec<_>>().join(" / "),
    ))
}

fn scratch(id: &str, what: &str) -> PathBuf {
    std::env::temp_dir().join(format!("forgo-probe-{}-{id}-{what}", std::process::id()))
}

/// Wall time of one clean build: `args` after `build`/`check`.
fn timed(dir: &Path, id: &str, args: &[&str]) -> Result<f64, String> {
    let target = scratch(id, "time");
    let _ = std::fs::remove_dir_all(&target);
    let t = Instant::now();
    let (ok, err) = cargo(dir, args, Some(&target))?;
    let secs = t.elapsed().as_secs_f64();
    let _ = std::fs::remove_dir_all(&target);
    if ok {
        Ok(secs)
    } else {
        Err(format!("{id}: {err}"))
    }
}

/// Clean build times in seconds: `cargo build --release` `repeats` times,
/// then once each with one job, `cargo check`, and a debug build.
pub fn build_times(dir: &Path, id: &str, repeats: usize) -> Result<Vec<f64>, String> {
    let mut v = Vec::new();
    let mut release = Vec::new();
    for _ in 0..repeats {
        release.push(timed(
            dir,
            id,
            &["build", "--release", "--locked", "--offline"],
        )?);
    }
    v.push(crate::child::median(release.iter().copied()));
    v.push(timed(
        dir,
        id,
        &["build", "--release", "--locked", "--offline", "-j1"],
    )?);
    v.push(timed(dir, id, &["check", "--locked", "--offline"])?);
    v.push(timed(dir, id, &["build", "--locked", "--offline"])?);
    Ok(v)
}

/// The size in bytes of the probe built with `profile` (`size` or
/// `size-z`).
pub fn size(dir: &Path, id: &str, profile: &str) -> Result<f64, String> {
    let target = scratch(id, profile);
    let _ = std::fs::remove_dir_all(&target);
    let (ok, err) = cargo(
        dir,
        &["build", "--profile", profile, "--locked", "--offline"],
        Some(&target),
    )?;
    if !ok {
        return Err(format!("{id}: {err}"));
    }
    let exe = target
        .join(profile)
        .join(format!("probe{}", std::env::consts::EXE_SUFFIX));
    let len = std::fs::metadata(&exe)
        .map(|m| m.len() as f64)
        .map_err(|e| format!("{}: {e}", exe.display()));
    let _ = std::fs::remove_dir_all(&target);
    len
}

/// The baseline: reads the file and sums its bytes, with the standard
/// library only.
pub fn baseline() -> Probe {
    Probe {
        id: "std-only".into(),
        name: "std only (baseline)".into(),
        dependencies: String::new(),
        main: r#"fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let text = std::fs::read_to_string(path).expect("readable");
    let sum = text.bytes().fold(0u64, |a, b| a.rotate_left(5) ^ u64::from(b));
    println!("{sum}");
}
"#
        .into(),
    }
}
