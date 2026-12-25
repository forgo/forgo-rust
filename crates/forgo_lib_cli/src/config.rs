//! The config file: one `config.toml` for forgo and its plugins, `[forgo]`
//! for forgo's own settings and `[plugins.<name>]` for each plugin's.
//! Edits keep the file's layout and comments.

use forgo_lib_toml::{Document, ParseOptions, Value};
use std::path::{Path, PathBuf};

/// A config file, read (or empty, if there's none yet).
#[derive(Clone, Debug)]
pub struct Config {
    path: Option<PathBuf>,
    doc: Document,
}

impl Config {
    /// No settings.
    pub fn empty() -> Config {
        Config {
            path: None,
            doc: Document::parse("").expect("an empty document"),
        }
    }

    /// The file at `path`; empty if it doesn't exist.
    pub fn load(path: impl Into<PathBuf>) -> Result<Config, String> {
        let path = path.into();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut c = Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        c.path = Some(path);
        Ok(c)
    }

    /// Settings from TOML text.
    pub fn parse(text: &str) -> Result<Config, forgo_lib_toml::Error> {
        Ok(Config {
            path: None,
            doc: Document::parse_with(text, &ParseOptions::default().for_editing())?,
        })
    }

    /// The file it was loaded from.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The setting at `path`, a dotted key (`plugins.greet.name`), as text:
    /// strings as they are, numbers, booleans and dates as TOML writes
    /// them. Tables and arrays aren't settings: `None`.
    pub fn get(&self, path: &str) -> Option<String> {
        scalar(self.doc.get(path)?)
    }

    /// The setting `key` in the section at `section` (`["plugins",
    /// "greet"]`).
    pub fn get_in(&self, section: &[&str], key: &str) -> Option<String> {
        let mut path: Vec<&str> = section.to_vec();
        path.push(key);
        scalar(self.doc.get(path.as_slice())?)
    }

    /// Sets the setting at `path` (a dotted key): `true` and `false` as
    /// booleans, numbers as numbers, anything else as a string.
    pub fn set(&mut self, path: &str, value: &str) -> Result<(), forgo_lib_toml::Error> {
        if let Ok(b) = value.parse::<bool>() {
            self.doc.set(path, b)
        } else if let Ok(n) = value.parse::<i64>() {
            self.doc.set(path, n)
        } else if let Some(x) = value
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && value.contains('.'))
        {
            self.doc.set(path, x)
        } else {
            self.doc.set(path, value)
        }
    }

    /// Removes the setting at `path`; whether there was one.
    pub fn remove(&mut self, path: &str) -> Result<bool, forgo_lib_toml::Error> {
        self.doc.remove(path)
    }

    /// Every setting, as dotted keys and text, in the file's order.
    pub fn entries(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        fn walk(t: forgo_lib_toml::Table<'_>, prefix: &str, out: &mut Vec<(String, String)>) {
            for (k, v) in t.iter() {
                let key = if prefix.is_empty() {
                    quote_key(k)
                } else {
                    format!("{prefix}.{}", quote_key(k))
                };
                match v.as_table() {
                    Some(sub) => walk(sub, &key, out),
                    None => {
                        if let Some(s) = scalar(v) {
                            out.push((key, s));
                        }
                    }
                }
            }
        }
        walk(self.doc.root(), "", &mut out);
        out
    }

    /// Writes the settings back to the file they were loaded from (made,
    /// with its directory, if new), through a temporary file so a reader
    /// never sees half of it.
    pub fn save(&self) -> Result<(), String> {
        let path = self.path.as_ref().ok_or("no file to save to")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, self.doc.to_string())
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

impl std::fmt::Display for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.doc)
    }
}

fn scalar(v: Value<'_>) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(b) = v.as_bool() {
        return Some(b.to_string());
    }
    if let Some(n) = v.as_i64() {
        return Some(n.to_string());
    }
    if let Some(x) = v.as_f64() {
        return Some(x.to_string());
    }
    v.as_datetime().map(|d| d.to_string())
}

fn quote_key(k: &str) -> String {
    if !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        k.to_string()
    } else {
        format!("{k:?}")
    }
}
