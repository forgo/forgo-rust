//! `forgo plugin install`, `upgrade` and `remove`: plugins built with
//! `cargo install` and put in forgo's `bin` directory, each change a
//! [`Lifecycle`] machine journaled step by step, so one that stops part
//! way (a crash, a power cut, Ctrl-C) is finished or undone by the next.
//!
//! An install builds into a staging directory, then swaps the new
//! program in (the old one aside), records it, and cleans up. Until the
//! swap nothing installed has changed, so an install stopped there is
//! undone; from the swap on, each step can run again, so one stopped
//! there is finished. A remove is the same from the swap on.

use crate::plugins::{self, valid_name};
use forgo_lib_cli::dirs::Dirs;
use forgo_lib_cli::{Failure, Matches};
use forgo_lib_state::{Machine, Step, advance};
use forgo_lib_toml::{Document, Table};
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The repository forgo and its own plugins are built from.
pub(crate) const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// The commit this forgo was built from, when known (`build.rs`).
const COMMIT: Option<&str> = option_env!("FORGO_COMMIT");

/// The plugins in this repository: each name, and the package it's in.
pub(crate) const KNOWN: &[(&str, &str)] = &[("pngcrypt", "forgo_pngcrypt")];

/// A git revision, as `cargo install` takes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Rev {
    /// `--rev`: a commit.
    Commit(String),
    /// `--tag`.
    Tag(String),
    /// `--branch`.
    Branch(String),
}

impl Rev {
    fn key(&self) -> &'static str {
        match self {
            Rev::Commit(_) => "rev",
            Rev::Tag(_) => "tag",
            Rev::Branch(_) => "branch",
        }
    }

    fn value(&self) -> &str {
        match self {
            Rev::Commit(s) | Rev::Tag(s) | Rev::Branch(s) => s,
        }
    }

    fn from_key(key: &str, value: &str) -> Option<Rev> {
        let v = value.to_string();
        match key {
            "rev" => Some(Rev::Commit(v)),
            "tag" => Some(Rev::Tag(v)),
            "branch" => Some(Rev::Branch(v)),
            _ => None,
        }
    }
}

impl fmt::Display for Rev {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rev::Commit(s) => write!(f, "commit {}", s.chars().take(12).collect::<String>()),
            Rev::Tag(s) => write!(f, "tag {s}"),
            Rev::Branch(s) => write!(f, "branch {s}"),
        }
    }
}

/// The revision of this repository that matches this forgo: the commit
/// it was built from, else its version's release tag.
pub(crate) fn forgo_rev(version: &str) -> Rev {
    match COMMIT {
        Some(c) => Rev::Commit(c.to_string()),
        None => Rev::Tag(format!("forgo@{version}")),
    }
}

/// Where a plugin is built from. More can come (a registry, once the
/// plugins are published); each is recorded so `upgrade` can build it
/// again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// One of this repository's own plugins ([`KNOWN`]), at the commit
    /// matching forgo unless pinned.
    Forgo { pin: Option<Rev> },
    /// Any git repository.
    Git { url: String, rev: Option<Rev> },
    /// A directory on this computer.
    Path { dir: PathBuf },
}

/// What forgo knows of a plugin it installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    pub name: String,
    pub source: Source,
    /// The package to build, when not the only one there.
    pub package: Option<String>,
    /// Built with `--locked`: the dependencies in its `Cargo.lock`
    /// (always, for [`Source::Forgo`]).
    pub locked: bool,
    /// The revision built, for [`Source::Forgo`].
    pub built: Option<Rev>,
}

impl Record {
    /// Where it came from, in a few words.
    pub(crate) fn describe(&self) -> String {
        match (&self.source, &self.built) {
            (Source::Forgo { pin }, built) => {
                let at = built.as_ref().or(pin.as_ref());
                let at = at.map(|r| format!(" at {r}")).unwrap_or_default();
                let pinned = if pin.is_some() { " (pinned)" } else { "" };
                format!("{REPOSITORY}{at}{pinned}")
            }
            (Source::Git { url, rev }, _) => match rev {
                Some(r) => format!("{url} at {r}"),
                None => url.clone(),
            },
            (Source::Path { dir }, _) => dir.display().to_string(),
        }
    }

    fn write_toml(&self, out: &mut String) {
        let kv = |out: &mut String, k: &str, v: &str| {
            out.push_str(&format!("{k} = {}\n", quote(v)));
        };
        match &self.source {
            Source::Forgo { pin } => {
                kv(out, "source", "forgo");
                if let Some(r) = pin {
                    kv(out, r.key(), r.value());
                }
            }
            Source::Git { url, rev } => {
                kv(out, "source", "git");
                kv(out, "url", url);
                if let Some(r) = rev {
                    kv(out, r.key(), r.value());
                }
            }
            Source::Path { dir } => {
                kv(out, "source", "path");
                kv(out, "path", &dir.to_string_lossy());
            }
        }
        if let Some(p) = &self.package {
            kv(out, "package", p);
        }
        if self.locked {
            out.push_str("locked = true\n");
        }
        if let Some(b) = &self.built {
            kv(out, &format!("built-{}", b.key()), b.value());
        }
    }

    fn from_toml(name: &str, t: Table<'_>) -> Option<Record> {
        let s = |k: &str| t.get(k).and_then(|v| v.as_str().map(str::to_string));
        let rev = |prefix: &str| {
            ["rev", "tag", "branch"]
                .iter()
                .find_map(|k| Rev::from_key(k, &s(&format!("{prefix}{k}"))?))
        };
        let source = match s("source")?.as_str() {
            "forgo" => Source::Forgo { pin: rev("") },
            "git" => Source::Git {
                url: s("url")?,
                rev: rev(""),
            },
            "path" => Source::Path {
                dir: PathBuf::from(s("path")?),
            },
            _ => return None,
        };
        Some(Record {
            name: name.to_string(),
            source,
            package: s("package"),
            locked: t.get("locked").and_then(|v| v.as_bool()) == Some(true),
            built: rev("built-"),
        })
    }
}

/// `s` as a TOML basic string.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Where installs happen.
#[derive(Clone, Debug)]
pub(crate) struct Places {
    /// Installed programs: forgo looks here first.
    pub bin: PathBuf,
    /// The journal, the record, staging and old programs.
    pub work: PathBuf,
    /// cargo's build directory, kept so upgrades build faster.
    pub target: PathBuf,
}

impl Places {
    pub(crate) fn new(dirs: &Dirs) -> Places {
        Places {
            bin: plugins::installed_dir(dirs),
            work: dirs.data.join("plugins"),
            target: dirs.cache.join("plugins-target"),
        }
    }

    fn program(name: &str) -> String {
        format!("forgo-{name}{}", std::env::consts::EXE_SUFFIX)
    }

    /// The installed program.
    pub(crate) fn exe(&self, name: &str) -> PathBuf {
        self.bin.join(Places::program(name))
    }

    /// cargo's `--root` for a build.
    pub(crate) fn staging(&self, name: &str) -> PathBuf {
        self.work.join("staging").join(name)
    }

    /// The program a build made.
    fn staged(&self, name: &str) -> PathBuf {
        self.staging(name).join("bin").join(Places::program(name))
    }

    /// The program an install replaced, or a remove removed, until it's
    /// cleaned up.
    fn old(&self, name: &str) -> PathBuf {
        self.work.join("old").join(Places::program(name))
    }

    pub(crate) fn journal(&self) -> PathBuf {
        self.work.join("journal.toml")
    }

    pub(crate) fn installed(&self) -> PathBuf {
        self.work.join("installed.toml")
    }
}

/// The plugins forgo installed, by name.
pub(crate) fn records(places: &Places) -> Result<Vec<Record>, String> {
    let path = places.installed();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let doc = Document::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    if let Some(t) = doc.root().get("plugins").and_then(|v| v.as_table()) {
        for (name, v) in t.iter() {
            if let Some(r) = v.as_table().and_then(|t| Record::from_toml(name, t)) {
                out.push(r);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn write_records(places: &Places, records: &[Record]) -> Result<(), String> {
    let mut text = String::from("# The plugins forgo installed. forgo writes this file.\n");
    for r in records {
        text.push_str(&format!("\n[plugins.{}]\n", r.name));
        r.write_toml(&mut text);
    }
    let path = places.installed();
    forgo_lib_data::fs::create_atomically(&path, text.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// A change to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Install(Record),
    Remove(String),
}

impl Job {
    pub(crate) fn name(&self) -> &str {
        match self {
            Job::Install(r) => &r.name,
            Job::Remove(n) => n,
        }
    }
}

/// The steps of a change, as a state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Nothing started.
    Ready,
    /// `cargo install` into staging.
    Build,
    /// The new program in, the old one aside.
    Swap,
    /// `installed.toml` updated.
    Record,
    /// Staging and the old program deleted.
    Clean,
    /// Staging deleted after a build that failed or was stopped.
    RollBack,
    /// Finished.
    Done,
    /// Undone: nothing changed.
    RolledBack,
    /// A step after the swap failed; the next change tries it again.
    Stuck,
}

impl Stage {
    /// The stages a journal can say a change was at.
    const JOURNALED: [Stage; 4] = [Stage::Build, Stage::Swap, Stage::Record, Stage::Clean];

    fn key(self) -> &'static str {
        match self {
            Stage::Build => "build",
            Stage::Swap => "swap",
            Stage::Record => "record",
            Stage::Clean => "clean",
            _ => "",
        }
    }
}

/// What happens to a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// Start an install.
    Install,
    /// Start a remove.
    Remove,
    /// Pick up a change the journal says stopped at this stage.
    Resume(Stage),
    /// The step worked.
    Ok,
    /// The step failed.
    Failed,
}

/// The step to perform on entering a stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Build,
    Swap,
    Record,
    Clean,
    RollBack,
    /// Delete the journal: the change is over.
    Forget,
}

/// A change's steps: install is build, swap, record, clean; remove is
/// swap, record, clean. A failed build is rolled back; a change resumed
/// from its journal is rolled back if it stopped building, else
/// finished.
pub(crate) struct Lifecycle;

impl Machine for Lifecycle {
    type State = Stage;
    type Event = Event;
    type Effect = Effect;

    fn on(&self, stage: &Stage, event: &Event) -> Step<Stage, Effect> {
        use Stage::*;
        match (stage, event) {
            (Ready, Event::Install) => Step::go(Build),
            (Ready, Event::Remove) => Step::go(Swap),
            (Ready, Event::Resume(Build)) => Step::go(RollBack),
            (Ready, Event::Resume(s @ (Swap | Record | Clean))) => Step::go(*s),
            (Build, Event::Ok) => Step::go(Swap),
            (Build, Event::Failed) => Step::go(RollBack),
            (Swap, Event::Ok) => Step::go(Record),
            (Record, Event::Ok) => Step::go(Clean),
            (Clean, Event::Ok) => Step::go(Done),
            (RollBack, Event::Ok) => Step::go(RolledBack),
            (Swap | Record | Clean | RollBack, Event::Failed) => Step::go(Stuck),
            _ => Step::unhandled(),
        }
    }

    fn enter(&self, stage: &Stage) -> Option<Effect> {
        match stage {
            Stage::Build => Some(Effect::Build),
            Stage::Swap => Some(Effect::Swap),
            Stage::Record => Some(Effect::Record),
            Stage::Clean => Some(Effect::Clean),
            Stage::RollBack => Some(Effect::RollBack),
            Stage::Done | Stage::RolledBack => Some(Effect::Forget),
            Stage::Ready | Stage::Stuck => None,
        }
    }
}

/// Builds `record` with its staging directory as cargo's `--root`.
pub(crate) type Build<'a> = dyn FnMut(&Record, &Places) -> Result<(), String> + 'a;

/// A change in progress: the machine's stage, the effect it asked for
/// next, and the first error.
pub(crate) struct Txn<'a> {
    places: &'a Places,
    job: Job,
    stage: Stage,
    next: Option<Effect>,
    error: Option<String>,
}

impl<'a> Txn<'a> {
    /// A change started by `event` ([`Event::Install`],
    /// [`Event::Remove`] or [`Event::Resume`]).
    pub(crate) fn new(places: &'a Places, job: Job, event: &Event) -> Txn<'a> {
        let mut t = Txn {
            places,
            job,
            stage: Stage::Ready,
            next: None,
            error: None,
        };
        t.send(event);
        t
    }

    fn send(&mut self, event: &Event) {
        let mut next = None;
        advance(&Lifecycle, &mut self.stage, event, |fx| next = Some(fx));
        self.next = next;
    }

    /// Performs the next step; `false` when there are none left.
    pub(crate) fn step(&mut self, build: &mut Build<'_>) -> bool {
        let Some(effect) = self.next.take() else {
            return false;
        };
        let result = self.perform(effect, build);
        if effect == Effect::Forget {
            // The end, whether or not the journal could be deleted: a
            // journal left behind is picked up again, harmlessly.
            if let Err(e) = result {
                self.error.get_or_insert(e);
            }
            return false;
        }
        match result {
            Ok(()) => self.send(&Event::Ok),
            Err(e) => {
                self.error.get_or_insert(e);
                self.send(&Event::Failed);
            }
        }
        true
    }

    /// Runs every step; how it ended.
    pub(crate) fn finish(mut self, build: &mut Build<'_>) -> (Stage, Option<String>) {
        while self.step(build) {}
        (self.stage, self.error)
    }

    fn perform(&mut self, effect: Effect, build: &mut Build<'_>) -> Result<(), String> {
        let p = self.places;
        let name = self.job.name().to_string();
        match effect {
            Effect::Build => {
                self.journal(Stage::Build)?;
                let Job::Install(record) = &self.job else {
                    unreachable!("only installs build")
                };
                remove_dir(&p.staging(&name))?;
                build(record, p)?;
                if !p.staged(&name).is_file() {
                    return Err(format!(
                        "the build made no program {}",
                        Places::program(&name)
                    ));
                }
                Ok(())
            }
            Effect::Swap => {
                self.journal(Stage::Swap)?;
                let (exe, old) = (p.exe(&name), p.old(&name));
                let aside = |exe: &Path| -> Result<(), String> {
                    std::fs::create_dir_all(old.parent().expect("in work")).map_err(io(&p.work))?;
                    std::fs::rename(exe, &old).map_err(io(exe))
                };
                match &self.job {
                    // Each part only if not done yet, so it can run again.
                    Job::Install(_) => {
                        let staged = p.staged(&name);
                        if staged.exists() {
                            if exe.exists() {
                                aside(&exe)?;
                            }
                            std::fs::create_dir_all(&p.bin).map_err(io(&p.bin))?;
                            std::fs::rename(&staged, &exe).map_err(io(&staged))?;
                        } else if !exe.exists() {
                            return Err(format!("{} is gone", staged.display()));
                        }
                    }
                    Job::Remove(_) => {
                        if exe.exists() {
                            aside(&exe)?;
                        }
                    }
                }
                Ok(())
            }
            Effect::Record => {
                self.journal(Stage::Record)?;
                let mut all = records(p)?;
                all.retain(|r| r.name != name);
                if let Job::Install(r) = &self.job {
                    all.push(r.clone());
                    all.sort_by(|a, b| a.name.cmp(&b.name));
                }
                write_records(p, &all)
            }
            Effect::Clean => {
                self.journal(Stage::Clean)?;
                // What's left over is only clutter: on Windows the old
                // program can't be deleted while it runs.
                let _ = remove_dir(&p.staging(&name));
                let _ = std::fs::remove_file(p.old(&name));
                // And their directories, once empty.
                let _ = std::fs::remove_dir(p.work.join("staging"));
                let _ = std::fs::remove_dir(p.work.join("old"));
                Ok(())
            }
            Effect::RollBack => remove_dir(&p.staging(&name)),
            Effect::Forget => match std::fs::remove_file(p.journal()) {
                Err(e) if e.kind() != ErrorKind::NotFound => Err(io(&p.journal())(e)),
                _ => Ok(()),
            },
        }
    }

    /// Writes the journal: this change, at `stage`.
    fn journal(&self, stage: Stage) -> Result<(), String> {
        let mut text =
            String::from("# A plugin change in progress. forgo finishes or undoes it next time.\n");
        text.push_str(&format!("step = {}\n", quote(stage.key())));
        match &self.job {
            Job::Install(r) => {
                text.push_str("op = \"install\"\n");
                text.push_str(&format!("name = {}\n\n[plugin]\n", quote(&r.name)));
                r.write_toml(&mut text);
            }
            Job::Remove(n) => {
                text.push_str(&format!("op = \"remove\"\nname = {}\n", quote(n)));
            }
        }
        let path = self.places.journal();
        forgo_lib_data::fs::create_atomically(&path, text.as_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// An I/O error, saying the path.
fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn remove_dir(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("{}: {e}", dir.display())),
        _ => Ok(()),
    }
}

/// The change a journal holds, and the stage it got to.
pub(crate) fn pending(places: &Places) -> Result<Option<(Job, Stage)>, String> {
    let path = places.journal();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let bad = || format!("{} isn't a journal forgo can read", path.display());
    let doc = Document::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = doc.root();
    let s = |k: &str| root.get(k).and_then(|v| v.as_str());
    let step = s("step").ok_or_else(bad)?;
    let stage = Stage::JOURNALED
        .into_iter()
        .find(|s| s.key() == step)
        .ok_or_else(bad)?;
    let name = s("name").filter(|n| valid_name(n)).ok_or_else(bad)?;
    let job = match s("op") {
        Some("install") => {
            let t = root
                .get("plugin")
                .and_then(|v| v.as_table())
                .ok_or_else(bad)?;
            Job::Install(Record::from_toml(name, t).ok_or_else(bad)?)
        }
        Some("remove") if stage != Stage::Build => Job::Remove(name.to_string()),
        _ => return Err(bad()),
    };
    Ok(Some((job, stage)))
}

/// Finishes or undoes a change the journal says stopped part way. What
/// was done, if there was one.
pub(crate) fn recover(places: &Places, build: &mut Build<'_>) -> Result<Option<String>, String> {
    let Some((job, stage)) = pending(places)? else {
        return Ok(None);
    };
    let what = match &job {
        Job::Install(_) => "install",
        Job::Remove(_) => "remove",
    };
    let name = job.name().to_string();
    match Txn::new(places, job, &Event::Resume(stage)).finish(build) {
        (Stage::Done, None) => Ok(Some(format!("finished the interrupted {what} of {name}"))),
        (Stage::RolledBack, None) => Ok(Some(format!("undid the interrupted {what} of {name}"))),
        (_, e) => Err(format!(
            "the interrupted {what} of {name} couldn't be finished: {}",
            e.unwrap_or_else(|| "it stopped".into())
        )),
    }
}

/// Builds `record` with `cargo install`, cargo's output going to
/// standard error. `CARGO` names the cargo to run, as cargo itself sets
/// it.
pub(crate) fn cargo_build(record: &Record, places: &Places) -> Result<(), String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut c = Command::new(&cargo);
    c.arg("install")
        .arg("--root")
        .arg(places.staging(&record.name))
        .arg("--target-dir")
        .arg(&places.target)
        .arg("--bin")
        .arg(format!("forgo-{}", record.name));
    let rev_args = |c: &mut Command, rev: &Option<Rev>| {
        if let Some(r) = rev {
            c.arg(format!("--{}", r.key())).arg(r.value());
        }
    };
    match &record.source {
        Source::Forgo { .. } => {
            c.args(["--git", REPOSITORY]);
            rev_args(&mut c, &record.built);
        }
        Source::Git { url, rev } => {
            c.arg("--git").arg(url);
            rev_args(&mut c, rev);
        }
        Source::Path { dir } => {
            c.arg("--path").arg(dir);
        }
    }
    if record.locked {
        c.arg("--locked");
    }
    if let Some(p) = &record.package {
        c.arg(p);
    }
    // cargo warns when its --root's bin isn't on PATH; this one is
    // only passed through.
    let staged_bin = places.staging(&record.name).join("bin");
    let mut path = vec![staged_bin];
    path.extend(
        std::env::var_os("PATH")
            .iter()
            .flat_map(std::env::split_paths),
    );
    if let Ok(path) = std::env::join_paths(path) {
        c.env("PATH", path);
    }
    c.stdin(Stdio::null())
        .stdout(Stdio::from(std::io::stderr()));
    let status = c
        .status()
        .map_err(|e| format!("can't run {}: {e}", Path::new(&cargo).display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo install failed ({status})"))
    }
}

/// The plugin `forgo plugin install` is asked for: where from, checked.
pub(crate) fn requested(m: &Matches, built_in: &[&str], version: &str) -> Result<Record, Failure> {
    let name = m.value("name").unwrap_or_default().to_string();
    if !valid_name(&name) {
        return Err(Failure::Usage(format!(
            "'{name}' can't be a plugin's name: lowercase letters, digits and dashes"
        )));
    }
    if built_in.contains(&name.as_str()) {
        return Err(Failure::Usage(format!(
            "'{name}' is one of forgo's own commands"
        )));
    }
    let revs: Vec<Rev> = [
        m.value("rev").map(|v| Rev::Commit(v.into())),
        m.value("tag").map(|v| Rev::Tag(v.into())),
        m.value("branch").map(|v| Rev::Branch(v.into())),
    ]
    .into_iter()
    .flatten()
    .collect();
    if revs.len() > 1 {
        return Err(Failure::Usage(
            "give one of --rev, --tag and --branch".into(),
        ));
    }
    let rev = revs.into_iter().next();
    let package = m.value("package").map(str::to_string);
    let source = match (m.value("git"), m.value("path")) {
        (Some(_), Some(_)) => {
            return Err(Failure::Usage("give --git or --path, not both".into()));
        }
        (Some(url), None) => Source::Git {
            url: url.to_string(),
            rev,
        },
        (None, Some(dir)) => {
            if rev.is_some() {
                return Err(Failure::Usage(
                    "--rev, --tag and --branch are for git sources".into(),
                ));
            }
            let dir =
                std::fs::canonicalize(dir).map_err(|e| Failure::error(format!("{dir}: {e}")))?;
            if dir.to_str().is_none() {
                return Err(Failure::error(format!(
                    "{}: forgo records only paths that are UTF-8",
                    dir.display()
                )));
            }
            Source::Path { dir }
        }
        (None, None) => {
            let Some((_, known)) = KNOWN.iter().find(|(n, _)| *n == name) else {
                let names: Vec<&str> = KNOWN.iter().map(|k| k.0).collect();
                return Err(Failure::error(format!(
                    "'{name}' isn't one of forgo's own plugins ({}); give --git URL or --path DIR",
                    names.join(", ")
                )));
            };
            return Ok(Record {
                built: Some(rev.clone().unwrap_or_else(|| forgo_rev(version))),
                name,
                source: Source::Forgo { pin: rev },
                package: Some(package.unwrap_or_else(|| known.to_string())),
                locked: true,
            });
        }
    };
    Ok(Record {
        name,
        source,
        package,
        locked: m.flag("locked"),
        built: None,
    })
}

/// What `upgrade` builds for `r`: `None` when it would build the same
/// thing again (a pinned commit or tag, or forgo's own commit, which it
/// already has).
pub(crate) fn upgraded(r: &Record, version: &str) -> Option<Record> {
    match &r.source {
        Source::Forgo { pin: None } => {
            let now = forgo_rev(version);
            (r.built.as_ref() != Some(&now)).then(|| Record {
                built: Some(now),
                ..r.clone()
            })
        }
        Source::Forgo { pin: Some(_) }
        | Source::Git {
            rev: Some(Rev::Commit(_) | Rev::Tag(_)),
            ..
        } => None,
        Source::Git { .. } | Source::Path { .. } => Some(r.clone()),
    }
}

/// Runs `job` (recovering any change left part way first), saying what
/// happened on `err`.
pub(crate) fn change(
    places: &Places,
    job: Job,
    err: &mut dyn std::io::Write,
    build: &mut Build<'_>,
) -> Result<(), Failure> {
    if let Some(note) = recover(places, build).map_err(Failure::Error)? {
        let _ = writeln!(err, "forgo: {note}");
    }
    let (event, what) = match &job {
        Job::Install(r) => {
            let _ = writeln!(err, "Building forgo-{} from {}", r.name, r.describe());
            (Event::Install, "install")
        }
        Job::Remove(_) => (Event::Remove, "remove"),
    };
    let name = job.name().to_string();
    match Txn::new(places, job, &event).finish(build) {
        (Stage::Done, None) => Ok(()),
        (Stage::RolledBack, e) => Err(Failure::error(format!(
            "couldn't {what} {name}, so nothing changed: {}",
            e.unwrap_or_default()
        ))),
        (_, e) => Err(Failure::error(format!(
            "the {what} of {name} stopped part way: {}; the next install, upgrade or remove tries again",
            e.unwrap_or_else(|| "it stopped".into())
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forgo_lib_state::Graph;

    struct Dir(PathBuf);

    impl Dir {
        fn new(tag: &str) -> Dir {
            let d = std::env::temp_dir().join(format!(
                "forgo-install-{tag}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }

        fn places(&self) -> Places {
            Places {
                bin: self.0.join("bin"),
                work: self.0.join("work"),
                target: self.0.join("target"),
            }
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn record(name: &str) -> Record {
        Record {
            name: name.into(),
            source: Source::Forgo { pin: None },
            package: Some("forgo_x".into()),
            locked: true,
            built: Some(Rev::Commit("a".repeat(40))),
        }
    }

    /// A build that "makes" a program holding `body`.
    fn fake(body: &'static str) -> impl FnMut(&Record, &Places) -> Result<(), String> {
        move |r: &Record, p: &Places| {
            let staged = p.staged(&r.name);
            std::fs::create_dir_all(staged.parent().unwrap()).unwrap();
            std::fs::write(&staged, body).unwrap();
            Ok(())
        }
    }

    fn read(p: &Path) -> Option<String> {
        std::fs::read_to_string(p).ok()
    }

    #[test]
    fn the_machine_has_no_surprises() {
        let events = [
            Event::Install,
            Event::Remove,
            Event::Resume(Stage::Build),
            Event::Resume(Stage::Swap),
            Event::Resume(Stage::Record),
            Event::Resume(Stage::Clean),
            Event::Ok,
            Event::Failed,
        ];
        let g = Graph::explore(&Lifecycle, Stage::Ready, &events, 100);
        assert!(g.is_complete());
        let all = [
            Stage::Ready,
            Stage::Build,
            Stage::Swap,
            Stage::Record,
            Stage::Clean,
            Stage::RollBack,
            Stage::Done,
            Stage::RolledBack,
            Stage::Stuck,
        ];
        assert!(g.unreachable(&all).is_empty());
        assert!(g.unhandled_events().is_empty());
        let mut ends: Vec<Stage> = g.dead_ends().into_iter().copied().collect();
        ends.sort_by_key(|s| *s as u8);
        assert_eq!(ends, [Stage::Done, Stage::RolledBack, Stage::Stuck]);
    }

    #[test]
    fn records_round_trip() {
        let d = Dir::new("records");
        let p = d.places();
        let all = vec![
            record("a"),
            Record {
                name: "b".into(),
                source: Source::Git {
                    url: "https://example.com/x \"y\".git".into(),
                    rev: Some(Rev::Branch("dev".into())),
                },
                package: None,
                locked: false,
                built: None,
            },
            Record {
                name: "c".into(),
                source: Source::Path {
                    dir: PathBuf::from("/some/where\\odd"),
                },
                package: None,
                locked: false,
                built: None,
            },
            Record {
                name: "d".into(),
                source: Source::Forgo {
                    pin: Some(Rev::Tag("forgo@1.0.0".into())),
                },
                package: Some("forgo_d".into()),
                locked: false,
                built: Some(Rev::Tag("forgo@1.0.0".into())),
            },
        ];
        write_records(&p, &all).unwrap();
        assert_eq!(records(&p).unwrap(), all);
    }

    #[test]
    fn an_install_puts_the_program_in_and_records_it() {
        let d = Dir::new("install");
        let p = d.places();
        let (stage, err) =
            Txn::new(&p, Job::Install(record("x")), &Event::Install).finish(&mut fake("new"));
        assert_eq!((stage, err), (Stage::Done, None));
        assert_eq!(read(&p.exe("x")).as_deref(), Some("new"));
        assert_eq!(records(&p).unwrap(), [record("x")]);
        assert!(!p.journal().exists());
        assert!(!p.staging("x").exists());
        assert!(!p.old("x").exists());
    }

    #[test]
    fn a_failed_build_changes_nothing() {
        let d = Dir::new("fails");
        let p = d.places();
        let mut fails = |r: &Record, p: &Places| {
            fake("half")(r, p).unwrap();
            Err("boom".to_string())
        };
        let (stage, err) =
            Txn::new(&p, Job::Install(record("x")), &Event::Install).finish(&mut fails);
        assert_eq!(stage, Stage::RolledBack);
        assert_eq!(err.as_deref(), Some("boom"));
        assert!(!p.exe("x").exists());
        assert!(!p.staging("x").exists());
        assert!(!p.journal().exists());
        assert!(records(&p).unwrap().is_empty());
    }

    #[test]
    fn a_build_that_makes_no_program_fails() {
        let d = Dir::new("noprog");
        let p = d.places();
        let mut nothing = |_: &Record, _: &Places| Ok(());
        let (stage, err) =
            Txn::new(&p, Job::Install(record("x")), &Event::Install).finish(&mut nothing);
        assert_eq!(stage, Stage::RolledBack);
        assert!(err.unwrap().contains("made no program"));
    }

    /// Installs or removes, stopping after `steps` steps as a crash
    /// would, then recovers; checks the end is all or nothing.
    fn crash_then_recover(job: Job, event: Event, already: bool) {
        let name = job.name().to_string();
        for steps in 0..8 {
            let d = Dir::new("crash");
            let p = d.places();
            if already {
                let (s, _) = Txn::new(&p, Job::Install(record(&name)), &Event::Install)
                    .finish(&mut fake("old"));
                assert_eq!(s, Stage::Done);
            }
            let mut t = Txn::new(&p, job.clone(), &event);
            let mut build = fake("new");
            let mut more = true;
            for _ in 0..steps {
                if !t.step(&mut build) {
                    more = false;
                    break;
                }
            }
            drop(t);
            let note = recover(&p, &mut fake("new")).unwrap();
            assert!(!p.journal().exists(), "steps {steps}");
            assert!(!p.staging(&name).exists(), "steps {steps}");
            assert!(!p.old(&name).exists(), "steps {steps}");
            let program = read(&p.exe(&name));
            let recorded = records(&p).unwrap();
            match (&job, &program) {
                (Job::Install(r), Some(body)) if body == "new" => {
                    assert_eq!(recorded, std::slice::from_ref(r), "steps {steps}")
                }
                (Job::Install(_), _) => {
                    // Undone: as before.
                    assert!(note.is_none() || note.as_deref().unwrap().starts_with("undid"));
                    assert_eq!(
                        program.as_deref(),
                        already.then_some("old"),
                        "steps {steps}"
                    );
                    assert_eq!(recorded.len(), usize::from(already), "steps {steps}");
                }
                (Job::Remove(_), None) => assert!(recorded.is_empty(), "steps {steps}"),
                (Job::Remove(_), Some(_)) => {
                    // Not started: nothing to recover.
                    assert!(note.is_none(), "steps {steps}");
                    assert_eq!(recorded.len(), 1, "steps {steps}");
                }
            }
            if !more {
                break;
            }
        }
    }

    #[test]
    fn a_stopped_install_is_finished_or_undone() {
        crash_then_recover(Job::Install(record("x")), Event::Install, false);
    }

    #[test]
    fn a_stopped_replacement_is_finished_or_undone() {
        crash_then_recover(Job::Install(record("x")), Event::Install, true);
    }

    #[test]
    fn a_stopped_remove_is_finished() {
        crash_then_recover(Job::Remove("x".into()), Event::Remove, true);
    }

    #[test]
    fn a_swap_stopped_halfway_is_finished() {
        // The old program aside, the new one not yet in.
        let d = Dir::new("half");
        let p = d.places();
        Txn::new(&p, Job::Install(record("x")), &Event::Install).finish(&mut fake("old"));
        let mut t = Txn::new(&p, Job::Install(record("x")), &Event::Install);
        assert!(t.step(&mut fake("new"))); // built
        drop(t);
        std::fs::create_dir_all(p.old("x").parent().unwrap()).unwrap();
        std::fs::rename(p.exe("x"), p.old("x")).unwrap();
        let t = Txn::new(&p, Job::Install(record("x")), &Event::Install);
        t.journal(Stage::Swap).unwrap();
        drop(t);
        let note = recover(&p, &mut fake("unused")).unwrap();
        assert!(note.unwrap().starts_with("finished"));
        assert_eq!(read(&p.exe("x")).as_deref(), Some("new"));
        assert!(!p.old("x").exists());
    }

    #[test]
    fn a_journal_forgo_cant_read_is_an_error() {
        let d = Dir::new("bad");
        let p = d.places();
        std::fs::create_dir_all(&p.work).unwrap();
        std::fs::write(
            p.journal(),
            "step = \"swap\"\nop = \"install\"\nname = \"x\"\n",
        )
        .unwrap();
        assert!(pending(&p).is_err());
        std::fs::write(
            p.journal(),
            "step = \"build\"\nop = \"remove\"\nname = \"x\"\n",
        )
        .unwrap();
        assert!(pending(&p).is_err());
        std::fs::write(
            p.journal(),
            "step = \"swap\"\nop = \"remove\"\nname = \"../x\"\n",
        )
        .unwrap();
        assert!(pending(&p).is_err());
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("a\"b\\c\n\u{1}"), "\"a\\\"b\\\\c\\n\\u0001\"");
        let doc = Document::parse(&format!("k = {}", quote("tab\there \u{7f} é"))).unwrap();
        assert_eq!(
            doc.root().get("k").unwrap().as_str(),
            Some("tab\there \u{7f} é")
        );
    }
}
