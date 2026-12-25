//! The plugin manifest: what `forgo-<name> --forgo-manifest` prints, so
//! `forgo` can list, check and describe a plugin without running it for
//! real.

use crate::spec::Command;
use forgo_lib_toml::{Document, Item};

/// The version of the protocol between forgo and its plugins.
pub const PROTOCOL: u32 = 1;

/// A plugin's manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The plugin's name: `greet` for `forgo-greet`.
    pub name: String,
    /// Its version.
    pub version: String,
    /// The protocol it speaks.
    pub protocol: u32,
    /// The forgo versions it works with, as a semver requirement, if it
    /// says.
    pub requires_forgo: Option<String>,
    /// What it does.
    pub description: String,
    /// Its commands, outermost first: each one's path (subcommand names
    /// joined by spaces, empty for the top) and description.
    pub commands: Vec<(String, String)>,
}

impl Manifest {
    /// The manifest of a program with spec `root` and `version`.
    pub fn of(root: &Command, version: &str, requires_forgo: Option<&str>) -> Manifest {
        let mut commands = Vec::new();
        fn walk(c: &Command, path: &mut Vec<String>, out: &mut Vec<(String, String)>) {
            out.push((path.join(" "), c.about.clone()));
            for sub in c.commands.iter().filter(|s| !s.hidden) {
                path.push(sub.name.clone());
                walk(sub, path, out);
                path.pop();
            }
        }
        walk(root, &mut Vec::new(), &mut commands);
        Manifest {
            name: root
                .name
                .strip_prefix("forgo-")
                .unwrap_or(&root.name)
                .to_string(),
            version: version.to_string(),
            protocol: PROTOCOL,
            requires_forgo: requires_forgo.map(str::to_string),
            description: root.about.clone(),
            commands,
        }
    }

    /// The manifest as TOML.
    pub fn to_toml(&self) -> String {
        let mut entries = vec![
            ("name", Item::from(self.name.as_str())),
            ("version", Item::from(self.version.as_str())),
            ("protocol", Item::from(i64::from(self.protocol))),
        ];
        if let Some(r) = &self.requires_forgo {
            entries.push(("requires-forgo", Item::from(r.as_str())));
        }
        entries.push(("description", Item::from(self.description.as_str())));
        entries.push((
            "commands",
            Item::array(self.commands.iter().map(|(path, about)| {
                Item::table([
                    ("path", Item::from(path.as_str())),
                    ("about", Item::from(about.as_str())),
                ])
            })),
        ));
        Item::table(entries)
            .to_toml_string()
            .expect("a table of strings and numbers")
    }

    /// A manifest read back from its TOML.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let doc = Document::parse(text).map_err(|e| e.to_string())?;
        let s = |key: &str| -> Result<String, String> {
            doc.get(key)
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .ok_or_else(|| format!("the manifest has no '{key}'"))
        };
        let protocol = doc
            .get("protocol")
            .and_then(|v| v.as_u64())
            .and_then(|p| u32::try_from(p).ok())
            .ok_or("the manifest has no 'protocol'")?;
        let mut commands = Vec::new();
        if let Some(list) = doc.get("commands").and_then(|v| v.as_array()) {
            for c in list.iter() {
                let t = c.as_table().ok_or("a command that isn't a table")?;
                let path = t.get("path").and_then(|v| v.as_str()).unwrap_or_default();
                let about = t.get("about").and_then(|v| v.as_str()).unwrap_or_default();
                commands.push((path.to_string(), about.to_string()));
            }
        }
        Ok(Manifest {
            name: s("name")?,
            version: s("version")?,
            protocol,
            requires_forgo: doc
                .get("requires-forgo")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            description: s("description").unwrap_or_default(),
            commands,
        })
    }
}
