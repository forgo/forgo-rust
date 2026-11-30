//! The scoreboard: for every scored metric and input, forgo against the
//! best other crate, a win, tie or loss, and why.

use crate::machine::Machine;
use crate::runs::{Run, across};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Better {
    Higher,
    Lower,
}

/// A scored number: the `index`th value of a section's cells.
pub struct Scored {
    pub section: &'static str,
    pub index: usize,
    /// As shown in the scoreboard ("Parse and walk, MB/s").
    pub metric: &'static str,
    pub better: Better,
    /// The forgo crate (or variant) scored; other forgo variants are left
    /// out of "best other".
    pub forgo: &'static str,
    pub format: fn(f64) -> String,
    /// Which of the section's inputs are scored, on this machine.
    pub pick: fn(&Machine, &str) -> bool,
}

/// Scores every input.
pub fn every(_: &Machine, _: &str) -> bool {
    true
}

/// Why a metric ties or loses. `input` empty: every input.
pub struct Reason {
    pub metric: &'static str,
    pub input: &'static str,
    pub why: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Win,
    Tie,
    Loss,
    /// No other crate does this.
    Only,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Win => "**win**",
            Verdict::Tie => "tie",
            Verdict::Loss => "loss",
            Verdict::Only => "only forgo",
        }
    }
}

pub struct Row {
    pub metric: &'static str,
    pub input: String,
    pub forgo: Option<f64>,
    pub best: Option<(String, f64)>,
    pub verdict: Verdict,
    /// How much better forgo is (negative: worse), median over runs.
    pub margin: f64,
    pub why: Option<&'static str>,
    pub format: fn(f64) -> String,
}

/// A difference under this is a tie.
pub const TIE: f64 = 0.03;

fn ratio(better: Better, forgo: f64, other: f64) -> f64 {
    match better {
        Better::Higher => forgo / other,
        Better::Lower => {
            if forgo == 0.0 {
                if other == 0.0 { 1.0 } else { f64::INFINITY }
            } else {
                other / forgo
            }
        }
    }
}

/// The scoreboard rows, judged over every run: a win when forgo is at
/// least 3% better in every run, a loss when it is at least 3% worse in
/// the median run, otherwise a tie.
pub fn rows(runs: &[Run], scored: &[Scored], reasons: &[Reason], forgo_prefix: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let Some(first) = runs.first() else {
        return out;
    };
    for s in scored {
        let inputs: Vec<String> = first
            .inputs(s.section)
            .into_iter()
            .filter(|i| (s.pick)(&first.machine, i))
            .collect();
        for input in inputs {
            let forgo = across(runs, s.section, s.forgo, &input, s.index);
            let others: Vec<(String, f64)> = first
                .crates(s.section)
                .into_iter()
                .filter(|c| !c.starts_with(forgo_prefix))
                .filter_map(|c| across(runs, s.section, &c, &input, s.index).map(|v| (c, v)))
                .collect();
            let best = others
                .into_iter()
                .fold(None::<(String, f64)>, |acc, (c, v)| match acc {
                    Some((_, b)) if ratio(s.better, b, v) >= 1.0 => acc,
                    _ => Some((c, v)),
                });
            let why = reasons
                .iter()
                .find(|r| r.metric == s.metric && (r.input.is_empty() || r.input == input))
                .map(|r| r.why);
            let (verdict, margin) = match (&forgo, &best) {
                (None, _) => (Verdict::Loss, f64::NAN),
                (Some(_), None) => (Verdict::Only, f64::NAN),
                (Some(_), Some((krate, _))) => {
                    let ratios: Vec<f64> = runs
                        .iter()
                        .filter_map(|r| {
                            let f = r.value(s.section, s.forgo, &input, s.index)?;
                            let o = r.value(s.section, krate, &input, s.index)?;
                            Some(ratio(s.better, f, o))
                        })
                        .collect();
                    let mid = crate::child::median(ratios.iter().copied());
                    let verdict = if !ratios.is_empty() && ratios.iter().all(|&r| r >= 1.0 + TIE) {
                        Verdict::Win
                    } else if mid <= 1.0 / (1.0 + TIE) {
                        Verdict::Loss
                    } else {
                        Verdict::Tie
                    };
                    (verdict, mid - 1.0)
                }
            };
            out.push(Row {
                metric: s.metric,
                input,
                forgo,
                best,
                verdict,
                margin,
                why,
                format: s.format,
            });
        }
    }
    out
}

/// The scoreboard as a markdown table.
pub fn render(rows: &[Row], forgo_name: &str) -> String {
    let mut s = format!(
        "| Metric | Input | {forgo_name} | Best other | Result | Margin | Why |\n|---|---|--:|---|---|--:|---|\n"
    );
    for r in rows {
        let forgo = r.forgo.map_or("failed".to_string(), r.format);
        let best = r.best.as_ref().map_or("—".to_string(), |(c, v)| {
            format!("{} ({c})", (r.format)(*v))
        });
        let margin = if r.margin.is_nan() {
            "—".to_string()
        } else if r.margin.is_infinite() {
            "∞".to_string()
        } else {
            format!("{:+.0}%", r.margin * 100.0)
        };
        // A reason explains a tie or a loss (one reason can cover a
        // metric's every input, wins included, where it's hidden).
        let why = match (r.verdict, r.why) {
            (Verdict::Win | Verdict::Only, _) => String::new(),
            (_, Some(w)) => w.to_string(),
            (_, None) => "**no reason given**".to_string(),
        };
        s.push_str(&format!(
            "| {} | {} | {forgo} | {best} | {} | {margin} | {why} |\n",
            r.metric,
            r.input,
            r.verdict.label()
        ));
    }
    s
}

/// A count of wins, ties and losses.
pub fn tally(rows: &[Row]) -> String {
    let n = |v: Verdict| rows.iter().filter(|r| r.verdict == v).count();
    let count = |k: usize, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
    format!(
        "{}, {}, {}{}",
        count(n(Verdict::Win), "win", "wins"),
        count(n(Verdict::Tie), "tie", "ties"),
        count(n(Verdict::Loss), "loss", "losses"),
        match n(Verdict::Only) {
            0 => String::new(),
            k => format!(", and {k} that only forgo does"),
        }
    )
}

/// What keeps these runs from being published: too few or quick runs,
/// different commits or uncommitted changes, a busy or throttled machine,
/// a self-check spread over 3%, or a tie or loss without a reason.
/// `self_check` is `(section, forgo, forgo again)`.
pub fn problems(runs: &[Run], rows: &[Row], self_check: Option<(&str, &str, &str)>) -> Vec<String> {
    let mut p = Vec::new();
    if runs.len() < 3 {
        p.push(format!("{} run(s); publishing needs 3", runs.len()));
    }
    for r in runs {
        let name = &r.started;
        if r.quick {
            p.push(format!("{name}: a quick run"));
        }
        if r.dirty {
            p.push(format!("{name}: measured with uncommitted changes"));
        }
        if r.commit != runs[0].commit {
            p.push(format!(
                "{name}: commit {} differs from {}",
                r.commit, runs[0].commit
            ));
        }
        for s in &r.sections {
            if s.before.load[0] > s.max_load {
                p.push(format!(
                    "{name}: {} started at load {:.1} (over {})",
                    s.name, s.before.load[0], s.max_load
                ));
            }
            if s.before.ac_power == Some(false) || s.after.ac_power == Some(false) {
                p.push(format!("{name}: {} ran on battery", s.name));
            }
            if s.before.cpu_limit.is_some_and(|l| l < 100)
                || s.after.cpu_limit.is_some_and(|l| l < 100)
            {
                p.push(format!("{name}: {} ran with the CPU speed limited", s.name));
            }
        }
        if let Some((section, a, b)) = self_check {
            for input in r.inputs(section) {
                if let (Some(x), Some(y)) = (
                    r.value(section, a, &input, 0),
                    r.value(section, b, &input, 0),
                ) {
                    let spread = (x - y).abs() / x.max(y);
                    if spread > TIE {
                        p.push(format!(
                            "{name}: forgo timed against itself differs by {:.1}% on {input}",
                            spread * 100.0
                        ));
                    }
                }
            }
        }
    }
    for r in rows {
        if matches!(r.verdict, Verdict::Tie | Verdict::Loss) && r.why.is_none() {
            p.push(format!(
                "no reason for the {} on {} ({})",
                r.verdict.label(),
                r.input,
                r.metric
            ));
        }
    }
    p
}
