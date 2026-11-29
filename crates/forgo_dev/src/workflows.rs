//! The crate lists in the GitHub workflows, edited with forgo_lib_yaml.
//!
//! - `ci.yaml`: every `jobs.<job>.strategy.matrix.project` list.
//! - `release.yaml`: `on.workflow_dispatch.inputs.project.options`, the
//!   crates a release can be started for, and its `default`.
//!
//! Lists stay sorted and deduplicated and keep their style (`[a, b]` or
//! `- a` lines); everything else in the file is kept byte for byte, or
//! the edit fails ([`Stream::to_string_preserving`]). An item that isn't a
//! string (an alias, a number) is an error rather than something to
//! rewrite.

use crate::error::{Error, Result, failed};
use forgo_lib_yaml::{Elem, Path, Stream};

/// The CI workflow, relative to the workspace root.
pub const CI_YAML: &str = ".github/workflows/ci.yaml";
/// The release workflow, relative to the workspace root.
pub const RELEASE_YAML: &str = ".github/workflows/release.yaml";

const CI_MATRIX: &str = "jobs.*.strategy.matrix.project";
const RELEASE_OPTIONS: &str = "on.workflow_dispatch.inputs.project.options";
const RELEASE_DEFAULT: &str = "on.workflow_dispatch.inputs.project.default";

/// What to do with a crate name in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change<'a> {
    /// Add it (no effect if it's there).
    Add(&'a str),
    /// Remove it (no effect if it's not there).
    Remove(&'a str),
}

/// `ci.yaml` with the change applied to every CI matrix project list.
/// `Ok(None)` if nothing changes; an error if the file has no such list.
pub fn edit_ci_matrix(text: &str, change: Change<'_>) -> Result<Option<String>> {
    let mut stream = parse(text, CI_YAML)?;
    let lists = edit_lists(&mut stream, CI_MATRIX, change, CI_YAML)?;
    if lists.matched == 0 {
        return failed(format!(
            "{CI_YAML}: no `jobs.<job>.strategy.matrix.project` list to edit"
        ));
    }
    write(&stream, lists.changed, CI_YAML)
}

/// `release.yaml` with the change applied to the release project choices.
///
/// When a removal takes away the choice `default` names, `default` moves to
/// the first remaining choice (it is never changed when adding). With
/// `required`, a missing list is an error; otherwise there's nothing to
/// change.
pub fn edit_release_options(
    text: &str,
    change: Change<'_>,
    required: bool,
) -> Result<Option<String>> {
    let mut stream = parse(text, RELEASE_YAML)?;
    let lists = edit_lists(&mut stream, RELEASE_OPTIONS, change, RELEASE_YAML)?;
    if lists.matched == 0 {
        if required {
            return failed(format!(
                "{RELEASE_YAML}: no `on.workflow_dispatch.inputs.project.options` list to edit"
            ));
        }
        return Ok(None);
    }
    let mut changed = lists.changed;
    if let Change::Remove(name) = change {
        for doc in stream.iter_mut() {
            if doc.get(RELEASE_DEFAULT).and_then(Elem::as_str) != Some(name) {
                continue;
            }
            let Some(first) = lists.remaining.first() else {
                return failed(format!(
                    "{RELEASE_YAML}: removing `{name}` leaves no project for `default`"
                ));
            };
            doc.set(RELEASE_DEFAULT, first.as_str())
                .map_err(|e| e.with_file(RELEASE_YAML))?;
            changed = true;
        }
    }
    write(&stream, changed, RELEASE_YAML)
}

fn parse(text: &str, file: &str) -> Result<Stream> {
    Ok(Stream::parse(text).map_err(|e| e.with_file(file))?)
}

/// What editing the lists at a path did.
struct Lists {
    /// How many lists the path matched.
    matched: usize,
    changed: bool,
    /// The items of the last list matched, after the edit.
    remaining: Vec<String>,
}

/// Apply `change` to each list at `path` (a wildcard path): only the lists
/// that are there, so a job without a matrix doesn't get one.
fn edit_lists(stream: &mut Stream, path: &str, change: Change<'_>, file: &str) -> Result<Lists> {
    let mut lists = Lists {
        matched: 0,
        changed: false,
        remaining: Vec::new(),
    };
    for doc in stream.iter_mut() {
        let found: Vec<Path<'static>> = doc
            .select(path)
            .filter(|(_, e)| e.as_seq().is_some())
            .map(|(at, _)| at)
            .collect();
        for at in found {
            lists.matched += 1;
            lists.changed |= doc
                .edit_string_set(&at, |names| match change {
                    Change::Add(name) => names.push(name.to_string()),
                    Change::Remove(name) => names.retain(|n| n != name),
                })
                .map_err(|e| e.with_file(file))?;
            lists.remaining = doc.get_as(&at).map_err(|e| e.with_file(file))?;
        }
    }
    Ok(lists)
}

fn write(stream: &Stream, changed: bool, file: &str) -> Result<Option<String>> {
    if !changed {
        return Ok(None);
    }
    stream
        .to_string_preserving()
        .map(Some)
        .map_err(|e| Error::Failed(format!("{}; edit it by hand", e.with_file(file))))
}

/// Lines of `text` that still mention `name` as a whole word, as
/// `(line number, line)`.
pub fn mentions<'t>(text: &'t str, name: &str) -> Vec<(usize, &'t str)> {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            line.match_indices(name).any(|(i, _)| {
                let before = line[..i].chars().next_back();
                let after = line[i + name.len()..].chars().next();
                !before.is_some_and(is_word) && !after.is_some_and(is_word)
            })
        })
        .map(|(i, line)| (i + 1, line.trim()))
        .collect()
}
