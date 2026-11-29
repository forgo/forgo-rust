//! A run of a report's measurements, saved as JSON so RESULTS.md can be
//! rendered from several runs (and re-rendered without measuring again).

use crate::child::{Samples, median};
use crate::machine::{self, Conditions, Machine};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Everything one run measured, and the conditions it measured in.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    /// The library compared (`forgo_lib_toml`).
    pub bench: String,
    pub commit: String,
    /// Uncommitted changes in the tree.
    pub dirty: bool,
    pub started: String,
    pub seconds: f64,
    /// Fewer rounds than a full run.
    pub quick: bool,
    /// The cargo profile the binaries were built with (`release`).
    pub profile: String,
    pub machine: Machine,
    pub sections: Vec<Section>,
    pub cells: Vec<Cell>,
    #[serde(skip)]
    clock: Option<Instant>,
    /// How long a section waits for a quiet machine.
    #[serde(skip)]
    pub wait: Duration,
}

/// One section of measurements, and the conditions around it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub name: String,
    /// The 1-minute load average it waited for.
    pub max_load: f64,
    pub before: Conditions,
    pub after: Conditions,
}

/// The samples of one crate on one input in one section.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cell {
    pub section: String,
    #[serde(rename = "crate")]
    pub krate: String,
    pub input: String,
    /// Each sample's numbers (a fresh process each).
    pub values: Vec<Vec<f64>>,
    /// Why there are no numbers, when there aren't.
    pub failure: Option<String>,
}

impl Cell {
    /// The median over samples of the `i`th number.
    pub fn median(&self, i: usize) -> Option<f64> {
        let m = median(self.values.iter().filter_map(|v| v.get(i).copied()));
        (!m.is_nan()).then_some(m)
    }
}

impl Run {
    pub fn new(bench: &str, quick: bool) -> Run {
        let (commit, dirty) = machine::commit();
        Run {
            bench: bench.into(),
            commit,
            dirty,
            started: machine::now_utc(),
            seconds: 0.0,
            quick,
            profile: std::env::current_exe()
                .ok()
                .and_then(|p| Some(p.parent()?.file_name()?.to_string_lossy().into_owned()))
                .unwrap_or_default(),
            machine: machine::machine(),
            sections: Vec::new(),
            cells: Vec::new(),
            clock: Some(Instant::now()),
            wait: Duration::from_secs(15 * 60),
        }
    }

    /// Runs one section: waits until the machine is quiet (at most
    /// [`Run::wait`], 15 minutes unless changed), records the conditions before and after, and keeps the
    /// cells `f` returns.
    pub fn section(&mut self, name: &str, max_load: f64, f: impl FnOnce() -> Vec<Samples>) {
        eprintln!("{name}");
        let before = machine::wait_quiet(max_load, self.wait);
        let samples = f();
        let after = machine::conditions();
        self.sections.push(Section {
            name: name.into(),
            max_load,
            before,
            after,
        });
        self.cells.extend(samples.into_iter().map(|s| Cell {
            section: name.into(),
            krate: s.krate,
            input: s.input,
            values: s.values,
            failure: s.failure,
        }));
    }

    /// Adds cells measured without the scheduler (deterministic ones).
    pub fn add(&mut self, section: &str, krate: &str, input: &str, values: Vec<Vec<f64>>) {
        self.cells.push(Cell {
            section: section.into(),
            krate: krate.into(),
            input: input.into(),
            values,
            failure: None,
        });
    }

    pub fn cell(&self, section: &str, krate: &str, input: &str) -> Option<&Cell> {
        self.cells
            .iter()
            .find(|c| c.section == section && c.krate == krate && c.input == input)
    }

    /// The `i`th median of a cell.
    pub fn value(&self, section: &str, krate: &str, input: &str, i: usize) -> Option<f64> {
        self.cell(section, krate, input)?.median(i)
    }

    /// Inputs of a section, in the order first measured.
    pub fn inputs(&self, section: &str) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for c in self.cells.iter().filter(|c| c.section == section) {
            if !v.contains(&c.input) {
                v.push(c.input.clone());
            }
        }
        v
    }

    /// Crates of a section, in the order first measured.
    pub fn crates(&self, section: &str) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for c in self.cells.iter().filter(|c| c.section == section) {
            if !v.contains(&c.krate) {
                v.push(c.krate.clone());
            }
        }
        v
    }

    /// Writes the run to `dir/<started>.json`.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<PathBuf> {
        if let Some(c) = self.clock {
            self.seconds = c.elapsed().as_secs_f64();
        }
        std::fs::create_dir_all(dir)?;
        let name = format!("{}.json", self.started.replace(':', "-"));
        let path = dir.join(name);
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&path, text + "\n")?;
        Ok(path)
    }

    pub fn load(path: &Path) -> Result<Run, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// A value over several runs: the median of each run's median.
pub fn across(runs: &[Run], section: &str, krate: &str, input: &str, i: usize) -> Option<f64> {
    let m = median(
        runs.iter()
            .filter_map(|r| r.value(section, krate, input, i)),
    );
    (!m.is_nan()).then_some(m)
}

/// Why a cell has no value, from the first run that says.
pub fn failure(runs: &[Run], section: &str, krate: &str, input: &str) -> Option<String> {
    runs.iter()
        .filter_map(|r| r.cell(section, krate, input))
        .find_map(|c| c.failure.clone())
}
