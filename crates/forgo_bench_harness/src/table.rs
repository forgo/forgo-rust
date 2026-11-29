//! Markdown tables of saved results.

use crate::runs::{Run, across, failure};
use crate::score::Better;

/// A grid: a row per crate, a column per input; each cell the `index`th
/// value over the runs. The best in each column is bold. Cells without a
/// value show `—`, and why is listed under the table.
pub struct Grid<'a> {
    pub section: &'a str,
    pub index: usize,
    pub crates: Vec<String>,
    pub inputs: Vec<String>,
    /// Column titles (default: the input names).
    pub titles: Option<Vec<String>>,
    pub better: Better,
    pub format: fn(f64) -> String,
}

impl Grid<'_> {
    pub fn render(&self, runs: &[Run]) -> String {
        let titles = self.titles.clone().unwrap_or_else(|| self.inputs.clone());
        let mut s = format!(
            "| Crate | {} |\n|---|{}\n",
            titles.join(" | "),
            "--:|".repeat(titles.len())
        );
        let mut notes: Vec<String> = Vec::new();
        let value = |c: &str, i: &str| across(runs, self.section, c, i, self.index);
        let best: Vec<Option<f64>> = self
            .inputs
            .iter()
            .map(|i| {
                let vals = self.crates.iter().filter_map(|c| value(c, i));
                match self.better {
                    Better::Higher => {
                        vals.fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))))
                    }
                    Better::Lower => {
                        vals.fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.min(v))))
                    }
                }
            })
            .collect();
        for c in &self.crates {
            s.push_str(&format!("| {c} |"));
            for (k, i) in self.inputs.iter().enumerate() {
                match value(c, i) {
                    Some(v) => {
                        let text = (self.format)(v);
                        let others = self.crates.iter().filter(|o| value(o, i).is_some()).count();
                        if others > 1 && best[k].is_some_and(|b| (self.format)(b) == text) {
                            s.push_str(&format!(" **{text}** |"));
                        } else {
                            s.push_str(&format!(" {text} |"));
                        }
                    }
                    None => {
                        s.push_str(" — |");
                        if let Some(f) = failure(runs, self.section, c, i) {
                            let note = format!("{c}: {f}");
                            if !notes.contains(&note) {
                                notes.push(note);
                            }
                        }
                    }
                }
            }
            s.push('\n');
        }
        if !notes.is_empty() {
            s.push_str("\nNo number:\n\n");
            for n in notes {
                s.push_str(&format!("- {n}\n"));
            }
        }
        s
    }
}
