//! Where a program keeps its config, its data and its cache, by each
//! system's conventions.
//!
//! | | Linux and BSD | macOS | Windows |
//! |---|---|---|---|
//! | config | `$XDG_CONFIG_HOME/<app>` or `~/.config/<app>` | `~/.config/<app>` | `%APPDATA%\<app>` |
//! | data | `$XDG_DATA_HOME/<app>` or `~/.local/share/<app>` | `~/.local/share/<app>` | `%LOCALAPPDATA%\<app>` |
//! | cache | `$XDG_CACHE_HOME/<app>` or `~/.cache/<app>` | `~/Library/Caches/<app>` | `%LOCALAPPDATA%\<app>\cache` |
//!
//! On macOS the `XDG_*` variables are honoured too, as command-line tools
//! there do. `<APP>_HOME` (`FORGO_HOME`) overrides all three, with
//! `config`, `data` and `cache` beneath it: for portable installs, and for
//! tests.

use std::ffi::OsString;
use std::path::PathBuf;

/// The kinds of system, as far as directories go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    /// Linux, the BSDs and other Unix systems.
    Unix,
    /// macOS.
    MacOs,
    /// Windows.
    Windows,
}

impl Os {
    /// The system this program runs on.
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Unix
        }
    }
}

/// A program's three directories. Nothing is created: they are only
/// where things go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirs {
    /// Settings the user writes.
    pub config: PathBuf,
    /// Things the program keeps (installs, state).
    pub data: PathBuf,
    /// Things that can be made again.
    pub cache: PathBuf,
}

impl Dirs {
    /// The directories of `app` (`forgo`) on this system, from its
    /// environment; `None` if the home directory can't be found.
    pub fn of(app: &str) -> Option<Dirs> {
        Dirs::from_env(app, Os::current(), |k| std::env::var_os(k))
    }

    /// The directories of `app` on `os`, with `var` reading the
    /// environment.
    pub fn from_env(app: &str, os: Os, var: impl Fn(&str) -> Option<OsString>) -> Option<Dirs> {
        // Only absolute paths count, as the XDG spec says of its own.
        let path = |k: &str| {
            var(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .filter(|p| os == Os::Windows || p.is_absolute())
        };
        let home_var = format!("{}_HOME", app.to_uppercase().replace('-', "_"));
        if let Some(home) = path(&home_var) {
            return Some(Dirs {
                config: home.join("config"),
                data: home.join("data"),
                cache: home.join("cache"),
            });
        }
        match os {
            Os::Windows => {
                let roaming = path("APPDATA")?;
                let local = path("LOCALAPPDATA")?;
                Some(Dirs {
                    config: roaming.join(app),
                    data: local.join(app),
                    cache: local.join(app).join("cache"),
                })
            }
            Os::Unix | Os::MacOs => {
                let home = path("HOME")?;
                let xdg = |k: &str, default: PathBuf| path(k).unwrap_or(default).join(app);
                let cache = if os == Os::MacOs {
                    home.join("Library/Caches")
                } else {
                    home.join(".cache")
                };
                Some(Dirs {
                    config: xdg("XDG_CONFIG_HOME", home.join(".config")),
                    data: xdg("XDG_DATA_HOME", home.join(".local/share")),
                    cache: xdg("XDG_CACHE_HOME", cache),
                })
            }
        }
    }
}
