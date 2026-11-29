//! The machine and the conditions a run was measured in.

use serde::{Deserialize, Serialize};
use std::process::Command;
use std::time::{Duration, Instant};

/// The machine, recorded with every run.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Machine {
    pub os: String,
    pub arch: String,
    /// `hw.model` on macOS.
    pub model: String,
    pub cpu: String,
    /// Performance cores (all cores where there is one kind).
    pub p_cores: usize,
    /// Efficiency cores; 0 where there is one kind.
    pub e_cores: usize,
    pub logical_cpus: usize,
    pub memory_gib: f64,
    pub rustc: String,
}

/// Conditions at one moment: load, power and thermal limits.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Conditions {
    /// Load averages over 1, 5 and 15 minutes.
    pub load: [f64; 3],
    /// On AC power (`None`: unknown).
    pub ac_power: Option<bool>,
    /// The CPU speed limit in percent (`None`: unknown; 100: no limit).
    pub cpu_limit: Option<u32>,
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn sysctl(name: &str) -> Option<String> {
    output("sysctl", &["-n", name])
}

fn sysctl_usize(name: &str) -> Option<usize> {
    sysctl(name)?.parse().ok()
}

/// `rustc -V` of the toolchain in effect here (the bench crates pin it).
pub fn rustc() -> String {
    output("rustc", &["-V"]).unwrap_or_else(|| "rustc ?".into())
}

pub fn machine() -> Machine {
    let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
    let (p_cores, e_cores) = match (
        sysctl_usize("hw.perflevel0.physicalcpu"),
        sysctl_usize("hw.perflevel1.physicalcpu"),
    ) {
        (Some(p), Some(e)) => (p, e),
        (Some(p), None) => (p, 0),
        _ => (logical, 0),
    };
    let cpu = sysctl("machdep.cpu.brand_string")
        .or_else(|| {
            std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(|v| v.trim().to_string())
            })
        })
        .unwrap_or_default();
    let memory_gib = sysctl("hw.memsize")
        .and_then(|s| s.parse::<f64>().ok())
        .map_or(0.0, |b| b / (1u64 << 30) as f64);
    Machine {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        model: sysctl("hw.model").unwrap_or_default(),
        cpu,
        p_cores,
        e_cores,
        logical_cpus: logical,
        memory_gib,
        rustc: rustc(),
    }
}

fn load() -> [f64; 3] {
    // macOS: "{ 1.23 1.45 1.67 }"; Linux: /proc/loadavg "1.23 1.45 1.67 ...".
    let text = sysctl("vm.loadavg")
        .or_else(|| std::fs::read_to_string("/proc/loadavg").ok())
        .unwrap_or_default();
    let mut v = text
        .split(|c: char| c.is_whitespace() || c == '{' || c == '}')
        .filter_map(|w| w.parse::<f64>().ok());
    [
        v.next().unwrap_or(f64::NAN),
        v.next().unwrap_or(f64::NAN),
        v.next().unwrap_or(f64::NAN),
    ]
}

pub fn conditions() -> Conditions {
    let ac_power = output("pmset", &["-g", "batt"]).map(|s| s.contains("'AC Power'"));
    let cpu_limit = output("pmset", &["-g", "therm"]).map(|s| {
        s.lines()
            .find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == "CPU_Speed_Limit")
                    .then(|| v.trim().parse().ok())
                    .flatten()
            })
            .unwrap_or(100)
    });
    Conditions {
        load: load(),
        ac_power,
        cpu_limit,
    }
}

/// Waits until the 1-minute load average is under `max_load` (checking
/// every 10 s), for at most `max_wait`; reports on stderr. Returns the
/// conditions measuring starts in, whether or not the machine got quiet.
pub fn wait_quiet(max_load: f64, max_wait: Duration) -> Conditions {
    let start = Instant::now();
    let mut reported = false;
    loop {
        let c = conditions();
        if c.load[0] < max_load || c.load[0].is_nan() || start.elapsed() >= max_wait {
            if c.load[0] >= max_load {
                eprintln!(
                    "  load {:.1} is still over {max_load} after {} s: measuring anyway (recorded)",
                    c.load[0],
                    start.elapsed().as_secs()
                );
            }
            return c;
        }
        if !reported {
            eprintln!(
                "  waiting for the load average ({:.1}) to fall under {max_load}...",
                c.load[0]
            );
            reported = true;
        }
        std::thread::sleep(Duration::from_secs(10));
    }
}

/// Keeps a Mac from idle-sleeping while this process runs (`caffeinate`).
pub fn keep_awake() {
    if cfg!(target_vendor = "apple") {
        let pid = std::process::id().to_string();
        let _ = Command::new("caffeinate")
            .args(["-i", "-w", &pid])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// The repository's commit, and whether the tree has uncommitted changes.
pub fn commit() -> (String, bool) {
    let sha = output("git", &["rev-parse", "--short=12", "HEAD"]).unwrap_or_default();
    let dirty = output("git", &["status", "--porcelain", "--untracked-files=no"])
        .is_some_and(|s| !s.is_empty());
    (sha, dirty)
}

/// Now, as an RFC 3339 UTC timestamp.
pub fn now_utc() -> String {
    output("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]).unwrap_or_default()
}
