//! `cargo x toml`: read and set values in any TOML file, keeping the rest
//! of the file as it was (forgo_lib_toml).

use crate::error::{Error, Result, failed};
use crate::fsx::{self, Plan};
use crate::workspace;
use forgo_lib_toml::{Item, Path as KeyPath, Value};
use std::path::Path;

/// Help for `cargo x toml`.
pub const HELP: &str = "\
cargo x toml: values in TOML files

  get <file> <key>               Print the value (a string as its text,
                                 anything else as TOML)
  set <file> <key> <value>       Set it to a TOML value: '\"text\"', 42,
                                 true, [1, 2], { a = 1 }
  set --string <file> <key> <text>   Set it to the string <text>

<key> is a TOML key, dotted for nested tables, with [N] for an item of an
array: package.version, dependencies.\"my-crate\".features[0],
package[3].version. `set` makes missing tables, and keeps comments and
layout everywhere else. `get` exits with code 1 when the key isn't set.";

fn usage<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Usage(format!("toml: {}", msg.into())))
}

/// A key path: TOML's dotted keys (bare, "basic" or 'literal'), with `[N]`
/// for an item of an array (forgo_lib_toml's path syntax, without
/// wildcards).
fn parse_key(text: &str) -> Result<KeyPath<'_>> {
    let path = KeyPath::parse(text).map_err(|e| Error::Usage(format!("toml: {}", e.message())))?;
    if path.has_wildcard() {
        return usage(format!("`{text}`: `*` isn't supported here; name one key"));
    }
    Ok(path)
}

/// Run `cargo x toml <args>`; files are relative to `root`.
pub fn run(root: &Path, args: &[String]) -> Result<String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] | ["help"] => Ok(format!("{HELP}\n")),
        ["get", file, key] => {
            let path = root.join(file);
            let doc = workspace::parse(&fsx::read(&path)?, file)?;
            // Missing is "not set"; a value of another type on the way
            // (a key into an array) is an error that says so.
            match doc
                .get_as::<Option<Value>>(&parse_key(key)?)
                .map_err(|e| e.with_file(*file))?
            {
                Some(v) => Ok(match v.as_str() {
                    Some(s) => format!("{s}\n"),
                    None => format!("{v}\n"),
                }),
                None => Err(Error::Unmet(format!("{file}: `{key}` isn't set\n"))),
            }
        }
        ["set", "--string", file, key, text] => {
            set(root, file, key, Item::String(text.to_string()))
        }
        ["set", file, key, value] => {
            let item = value.parse::<Item>().map_err(|_| {
                Error::Usage(format!(
                    "toml: `{value}` isn't a TOML value (quote a string, '\"{value}\"', or use --string)"
                ))
            })?;
            set(root, file, key, item)
        }
        ["get", ..] => usage("get: expected <file> <key>"),
        ["set", ..] => usage("set: expected <file> <key> <value>, or --string <file> <key> <text>"),
        [other, ..] => usage(format!("unknown command `{other}` (expected get or set)")),
    }
}

fn set(root: &Path, file: &str, key: &str, value: Item) -> Result<String> {
    let path = root.join(file);
    let text = fsx::read(&path)?;
    let mut doc = workspace::parse(&text, file)?;
    let key_path = parse_key(key)?;
    if key_path.is_empty() {
        return failed("toml: no key");
    }
    doc.set(&key_path, value).map_err(|e| e.with_file(file))?;
    let new = doc.to_string();
    if new == text {
        return Ok(String::new());
    }
    let mut plan = Plan::new(root);
    plan.edit(path, new);
    plan.apply()?;
    Ok(plan.describe())
}
