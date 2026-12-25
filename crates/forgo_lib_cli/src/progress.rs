//! Progress on standard error, for terminals only: a bar redrawn in
//! place, at most every 50 ms, cleared when done.

use std::io::{IsTerminal, Stderr, Write};
use std::time::{Duration, Instant};

/// A progress line.
///
/// ```
/// use forgo_lib_cli::progress::Progress;
///
/// let mut out = Vec::new();
/// let mut p = Progress::new(&mut out, "Encoding", Some(4), true).every(std::time::Duration::ZERO);
/// p.set(1);
/// p.finish();
/// let text = String::from_utf8(out).unwrap();
/// assert!(text.contains("Encoding [#####...............]  25% 1/4"));
/// ```
pub struct Progress<W: Write> {
    out: W,
    label: String,
    total: Option<u64>,
    done: u64,
    drawn: Option<Instant>,
    every: Duration,
    enabled: bool,
}

impl Progress<Stderr> {
    /// On standard error, if it's a terminal that isn't `TERM=dumb`.
    pub fn stderr(label: impl Into<String>, total: Option<u64>) -> Progress<Stderr> {
        let on = std::io::stderr().is_terminal() && std::env::var("TERM").as_deref() != Ok("dumb");
        Progress::new(std::io::stderr(), label, total, on)
    }
}

impl<W: Write> Progress<W> {
    /// On `out`, drawn only if `enabled`; `total` units of work, if known.
    pub fn new(out: W, label: impl Into<String>, total: Option<u64>, enabled: bool) -> Progress<W> {
        Progress {
            out,
            label: label.into(),
            total,
            done: 0,
            drawn: None,
            every: Duration::from_millis(50),
            enabled,
        }
    }

    /// Redraws at most this often.
    pub fn every(mut self, interval: Duration) -> Progress<W> {
        self.every = interval;
        self
    }

    /// `done` units are done.
    pub fn set(&mut self, done: u64) {
        self.done = done;
        self.draw(false);
    }

    /// `n` more units are done.
    pub fn add(&mut self, n: u64) {
        self.set(self.done.saturating_add(n));
    }

    /// Clears the line.
    pub fn finish(mut self) {
        if self.enabled && self.drawn.is_some() {
            let _ = write!(self.out, "\r\x1b[K");
            let _ = self.out.flush();
        }
        self.enabled = false;
    }

    fn draw(&mut self, force: bool) {
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        if !force
            && self
                .drawn
                .is_some_and(|t| now.duration_since(t) < self.every)
        {
            return;
        }
        self.drawn = Some(now);
        let line = match self.total {
            Some(total) if total > 0 => {
                let f = (self.done.min(total) as f64) / total as f64;
                let cells = 20;
                let full = (f * cells as f64).round() as usize;
                format!(
                    "{} [{}{}] {:>3}% {}/{}",
                    self.label,
                    "#".repeat(full),
                    ".".repeat(cells - full),
                    (f * 100.0).floor() as u32,
                    self.done,
                    total
                )
            }
            _ => format!("{} {}", self.label, self.done),
        };
        let _ = write!(self.out, "\r\x1b[K{line}");
        let _ = self.out.flush();
    }
}

impl<W: Write> Drop for Progress<W> {
    fn drop(&mut self) {
        if self.enabled && self.drawn.is_some() {
            let _ = write!(self.out, "\r\x1b[K");
            let _ = self.out.flush();
        }
    }
}
