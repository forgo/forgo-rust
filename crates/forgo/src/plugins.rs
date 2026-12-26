//! forgo's side of its plugins: programs named `forgo-<name>`, found in
//! forgo's own `bin` directory first and then on `PATH`, run as
//! `forgo <name> …`, and asked for their manifests (forgo_lib_cli's
//! protocol) to be listed, described and checked.

use forgo_lib_cli::Failure;
use forgo_lib_cli::dirs::Dirs;
use forgo_lib_cli::manifest::{Manifest, PROTOCOL};
use forgo_lib_semver::{Req, Version};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

/// How long a plugin has to answer `--forgo-manifest`.
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(5);

/// A plugin found on this system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// `pngcrypt` for `forgo-pngcrypt`.
    pub name: String,
    /// The program forgo runs.
    pub path: PathBuf,
    /// Programs of the same name later in the search, which this one
    /// hides.
    pub shadowed: Vec<PathBuf>,
}

/// Where plugins are looked for, in order: the directory `forgo plugin
/// install` puts them in, then each directory on `PATH`.
pub(crate) fn search_path(dirs: Option<&Dirs>, path: Option<OsString>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = dirs.map(installed_dir).into_iter().collect();
    if let Some(path) = path {
        out.extend(std::env::split_paths(&path).filter(|p| !p.as_os_str().is_empty()));
    }
    out
}

/// The directory installed plugins go in: `bin` in forgo's data
/// directory.
pub(crate) fn installed_dir(dirs: &Dirs) -> PathBuf {
    dirs.data.join("bin")
}

/// The plugin name a file name is, if it is one: `forgo-<name>` (with
/// `.exe` on Windows), the name lowercase letters, digits and dashes.
pub(crate) fn plugin_name(file: &str) -> Option<&str> {
    let file = if cfg!(windows) {
        file.strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"))?
    } else {
        file
    };
    let name = file.strip_prefix("forgo-")?;
    valid_name(name).then_some(name)
}

/// Whether `name` can be a plugin's: lowercase ASCII letters, digits and
/// dashes, starting with a letter or digit.
pub(crate) fn valid_name(name: &str) -> bool {
    name.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `path` is a file this user can run.
fn runnable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Every plugin in `search`, by name: the first of each name, and those
/// it shadows.
pub(crate) fn discover(search: &[PathBuf]) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for dir in search {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut here: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let file = e.file_name();
                let name = plugin_name(file.to_str()?)?.to_string();
                let path = e.path();
                runnable(&path).then_some((name, path))
            })
            .collect();
        here.sort();
        for (name, path) in here {
            match found.iter_mut().find(|f| f.name == name) {
                Some(f) if f.path != path => f.shadowed.push(path),
                Some(_) => {}
                None => found.push(Found {
                    name,
                    path,
                    shadowed: Vec::new(),
                }),
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The program for plugin `name`, the first in `search`.
pub(crate) fn find(name: &str, search: &[PathBuf]) -> Option<PathBuf> {
    if !valid_name(name) {
        return None;
    }
    let file = format!("forgo-{name}{}", std::env::consts::EXE_SUFFIX);
    search
        .iter()
        .map(|dir| dir.join(&file))
        .find(|p| runnable(p))
}

/// The command that runs plugin `name` at `path`, as `forgo <name>`.
fn command(name: &str, path: &Path) -> Command {
    let mut c = Command::new(path);
    c.env("FORGO_INVOKED_AS", format!("forgo {name}"));
    c
}

/// Runs plugin `name` on `args`, in this process's place where the
/// system can (Unix), so its exit code and signals are forgo's.
pub(crate) fn run(name: &str, path: &Path, args: &[OsString]) -> ExitCode {
    let mut c = command(name, path);
    c.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = c.exec();
        eprintln!("forgo: {}: {e}", path.display());
        ExitCode::from(1)
    }
    #[cfg(not(unix))]
    {
        match c.status() {
            Ok(s) => ExitCode::from(s.code().map_or(1, |c| c.clamp(0, 255) as u8)),
            Err(e) => {
                eprintln!("forgo: {}: {e}", path.display());
                ExitCode::from(1)
            }
        }
    }
}

/// Plugin `name`'s answer to `args` (one of the protocol's questions):
/// what it writes, if it exits 0 within [`MANIFEST_TIMEOUT`].
pub(crate) fn ask(name: &str, path: &Path, args: &[&str]) -> Result<String, String> {
    let mut child = command(name, path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("can't run {}: {e}", path.display()))?;
    // Read as it writes, so a long answer can't fill the pipe and stall it.
    let mut stdout = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        stdout.read_to_end(&mut text).map(|_| text)
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < MANIFEST_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "didn't answer {} within {} seconds",
                    args[0],
                    MANIFEST_TIMEOUT.as_secs()
                ));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let text = reader
        .join()
        .map_err(|_| "its output couldn't be read".to_string())?
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("{} failed ({status})", args[0]));
    }
    String::from_utf8(text).map_err(|_| format!("its answer to {} isn't UTF-8", args[0]))
}

/// Plugin `name`'s manifest.
pub(crate) fn manifest(name: &str, path: &Path) -> Result<Manifest, String> {
    let text = ask(name, path, &["--forgo-manifest"])?;
    Manifest::parse(&text).map_err(|e| format!("its manifest: {e}"))
}

/// What's wrong with plugin `f` (whose manifest is `m`) for this forgo:
/// each problem, worst first. Empty when it's fine.
pub(crate) fn problems(f: &Found, m: &Result<Manifest, String>, forgo: &str) -> Vec<String> {
    let mut out = Vec::new();
    let m = match m {
        Ok(m) => m,
        Err(e) => return vec![e.clone()],
    };
    if m.protocol != PROTOCOL {
        out.push(format!(
            "it speaks protocol {}, and this forgo protocol {PROTOCOL}",
            m.protocol
        ));
    }
    if m.name != f.name {
        out.push(format!(
            "its manifest names it '{}', not '{}'",
            m.name, f.name
        ));
    }
    if let Some(req) = &m.requires_forgo {
        match (Req::cargo(req), Version::parse(forgo)) {
            (Ok(r), Ok(v)) if !r.matches(&v) => {
                out.push(format!("it needs forgo {req}, and this is forgo {forgo}"));
            }
            (Err(e), _) => out.push(format!("its forgo requirement '{req}': {e}")),
            _ => {}
        }
    }
    for s in &f.shadowed {
        out.push(format!("it hides {}", s.display()));
    }
    out
}

/// `forgo plugin list`: each plugin, its version and what it does.
pub(crate) fn list(found: &[Found], paths: bool) -> String {
    if found.is_empty() {
        return "No plugins. Plugins are programs named forgo-<name>, \
                in forgo's bin directory or on PATH.\n"
            .to_string();
    }
    let rows: Vec<(String, String, String)> = found
        .iter()
        .map(|f| match manifest(&f.name, &f.path) {
            Ok(m) => (f.name.clone(), m.version, m.description),
            Err(e) => (f.name.clone(), "?".into(), format!("({e})")),
        })
        .collect();
    let width = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
    let vwidth = rows.iter().map(|r| r.1.len()).max().unwrap_or(0);
    let mut out = String::new();
    for ((name, version, about), f) in rows.iter().zip(found) {
        out.push_str(&format!("{name:width$}  {version:vwidth$}  {about}\n"));
        if paths {
            out.push_str(&format!("{:width$}  {}\n", "", f.path.display()));
        }
    }
    out
}

/// `forgo plugin info NAME`.
pub(crate) fn info(f: &Found, forgo: &str) -> Result<String, Failure> {
    let m = manifest(&f.name, &f.path);
    let mut out = format!("{}\n  path: {}\n", f.name, f.path.display());
    if let Ok(m) = &m {
        out.push_str(&format!("  version: {}\n", m.version));
        out.push_str(&format!("  protocol: {}\n", m.protocol));
        if let Some(r) = &m.requires_forgo {
            out.push_str(&format!("  needs forgo: {r}\n"));
        }
        out.push_str(&format!("  {}\n", m.description));
        let commands: Vec<&(String, String)> =
            m.commands.iter().filter(|(p, _)| !p.is_empty()).collect();
        if !commands.is_empty() {
            out.push_str("\nCommands:\n");
            let width = commands.iter().map(|c| c.0.len()).max().unwrap_or(0) + f.name.len() + 7;
            for (path, about) in commands {
                let full = format!("forgo {} {path}", f.name);
                out.push_str(&format!("  {full:width$}  {about}\n"));
            }
        }
    }
    let problems = problems(f, &m, forgo);
    if !problems.is_empty() {
        out.push_str("\nProblems:\n");
        for p in problems {
            out.push_str(&format!("  {p}\n"));
        }
    }
    Ok(out)
}

/// `forgo plugin doctor`: every plugin checked. The report, and whether
/// all were fine.
pub(crate) fn doctor(found: &[Found], search: &[PathBuf], forgo: &str) -> (String, bool) {
    let mut out = String::from("Looking in:\n");
    for dir in search {
        out.push_str(&format!("  {}\n", dir.display()));
    }
    out.push('\n');
    let mut ok = true;
    for f in found {
        let m = manifest(&f.name, &f.path);
        let problems = problems(f, &m, forgo);
        match (&m, problems.is_empty()) {
            (Ok(m), true) => out.push_str(&format!("ok   {} {}\n", f.name, m.version)),
            _ => {
                ok = false;
                out.push_str(&format!("bad  {}\n", f.name));
                for p in problems {
                    out.push_str(&format!("       {p}\n"));
                }
            }
        }
    }
    if found.is_empty() {
        out.push_str("No plugins found.\n");
    }
    (out, ok)
}

/// A completion request for `forgo <plugin> …` (`words` as forgo got
/// them: a whole line for bash and PowerShell, else one word each),
/// rewritten as the plugin's own: `forgo-<plugin> …`. `None` when the
/// words don't name a plugin.
pub(crate) fn completion_words(words: &[String], bash_like: bool) -> Option<(String, Vec<String>)> {
    if bash_like {
        let line = words.first()?;
        let rest = line.trim_start();
        let (_prog, rest) = rest.split_once(char::is_whitespace)?;
        let rest = rest.trim_start();
        let (name, tail) = rest.split_once(char::is_whitespace)?;
        valid_name(name).then(|| (name.to_string(), vec![format!("forgo-{name} {tail}")]))
    } else {
        // The plugin's name must be a whole word, with one after it (the
        // one being completed), else it's forgo's own command being
        // completed.
        if words.len() < 3 || !valid_name(&words[1]) {
            return None;
        }
        let mut out = vec![format!("forgo-{}", words[1])];
        out.extend(words[2..].iter().cloned());
        Some((words[1].clone(), out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let exe = std::env::consts::EXE_SUFFIX;
        assert_eq!(
            plugin_name(&format!("forgo-pngcrypt{exe}")),
            Some("pngcrypt")
        );
        assert_eq!(plugin_name(&format!("forgo-a-b2{exe}")), Some("a-b2"));
        assert_eq!(plugin_name(&format!("forgo-{exe}")), None);
        assert_eq!(plugin_name(&format!("forgo--x{exe}")), None);
        assert_eq!(plugin_name(&format!("forgo-Up{exe}")), None);
        assert_eq!(plugin_name(&format!("forgo_x{exe}")), None);
        assert_eq!(plugin_name("forgo-x.sh"), None);
    }

    #[test]
    fn completion_words_name_the_plugin() {
        let w = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            completion_words(&w(&["forgo pngcrypt enc"]), true),
            Some(("pngcrypt".into(), w(&["forgo-pngcrypt enc"])))
        );
        assert_eq!(
            completion_words(&w(&["forgo pngcrypt "]), true),
            Some(("pngcrypt".into(), w(&["forgo-pngcrypt "])))
        );
        // Still completing the plugin's name: forgo's own.
        assert_eq!(completion_words(&w(&["forgo png"]), true), None);
        assert_eq!(
            completion_words(&w(&["forgo", "pngcrypt", "enc"]), false),
            Some(("pngcrypt".into(), w(&["forgo-pngcrypt", "enc"])))
        );
        assert_eq!(completion_words(&w(&["forgo", "png"]), false), None);
    }
}
