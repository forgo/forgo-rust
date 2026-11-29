//! What the `measure` and `measure-mem` binaries do: one measurement of one
//! crate on one input, in a fresh process, replied on stdout (see
//! `forgo_bench_harness::child`).
//!
//! `measure <section> <crate> <input> [threads] [--quick]`

use crate::{CONTENDERS, Contender};
use forgo_bench_harness::sample::{self, IsSync, NotSync};
use forgo_bench_harness::{alloc, child};
use forgo_lib_toml::{Document, ParseOptions, Seg};
use std::hint::black_box;
use std::time::Duration;

/// Sections and the binary each needs.
pub const MEMORY_SECTIONS: &[&str] = &["memory"];

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("sync") {
        sync_report();
        return;
    }
    match run(&args) {
        Ok(v) => child::reply_ok(&v),
        Err(e) => child::reply_err(&e),
    }
}

/// Which results are `Sync`, decided by the compiler.
fn sync_report() {
    println!("forgo_lib_toml Document: {}", IsSync::<Document>::SYNC);
    println!(
        "toml-spanner Document: {}",
        IsSync::<toml_spanner::Document<'static>>::SYNC
    );
    println!(
        "toml DeTable: {}",
        IsSync::<toml::Spanned<toml::de::DeTable<'static>>>::SYNC
    );
    println!("toml Table: {}", IsSync::<toml::Table>::SYNC);
    println!(
        "toml_edit DocumentMut: {}",
        IsSync::<toml_edit::DocumentMut>::SYNC
    );
    println!("serde_json Value: {}", IsSync::<serde_json::Value>::SYNC);
}

pub struct Timing {
    pub warm: Duration,
    pub window: Duration,
}

pub fn timing(quick: bool) -> Timing {
    if quick {
        Timing {
            warm: Duration::from_millis(50),
            window: Duration::from_millis(100),
        }
    } else {
        Timing {
            warm: Duration::from_millis(100),
            window: Duration::from_millis(250),
        }
    }
}

/// Thread runs are longer: every thread must warm up, and the window must
/// cover many calls of a large input on each.
pub fn thread_timing(quick: bool) -> Timing {
    if quick {
        Timing {
            warm: Duration::from_millis(100),
            window: Duration::from_millis(300),
        }
    } else {
        Timing {
            warm: Duration::from_millis(300),
            window: Duration::from_millis(1000),
        }
    }
}

/// The forgo crate timed a second time, to check the measurement itself.
pub const AGAIN: &str = "forgo_lib_toml (again)";

fn contender(name: &str) -> Result<&'static Contender, String> {
    let name = if name == AGAIN {
        "forgo_lib_toml"
    } else {
        name
    };
    CONTENDERS
        .iter()
        .find(|c| c.name == name)
        .ok_or_else(|| format!("no crate {name}"))
}

fn run(args: &[String]) -> Result<Vec<f64>, String> {
    let [section, krate, input, ..] = args else {
        return Err("usage: measure <section> <crate> <input> [threads] [--quick]".into());
    };
    let quick = args.iter().any(|a| a == "--quick");
    let t = timing(quick);
    let text: &'static str = Box::leak(crate::input_text(input)?.into_boxed_str());
    match section.as_str() {
        "speed" => {
            let c = contender(krate)?;
            if !(c.accepts)(text) {
                return Err("rejects the input".into());
            }
            let secs = sample::per_call(
                || {
                    black_box((c.load)(black_box(text)));
                },
                t.warm,
                t.window,
            );
            Ok(vec![text.len() as f64 / secs / 1e6])
        }
        "latency" => {
            let c = contender(krate)?;
            if !(c.accepts)(text) {
                return Err("rejects the input".into());
            }
            let n = if quick { 20_000 } else { 200_000 };
            let l = sample::latency(n, || {
                black_box((c.load)(black_box(text)));
            });
            Ok([l.cold, l.p50, l.p90, l.p99, l.p999]
                .iter()
                .map(|s| s * 1e6)
                .collect())
        }
        "memory" => {
            if !alloc::installed() {
                return Err("memory needs the measure-mem binary".into());
            }
            let c = contender(krate)?;
            let (accepted, m) = alloc::measure(|| (c.hold)(text));
            if !accepted {
                return Err("rejects the input".into());
            }
            if !m.checkpointed {
                return Err("its adapter doesn't record what the result keeps (held)".into());
            }
            // Page faults in a steady state: about half a second of calls.
            let t0 = std::time::Instant::now();
            black_box((c.load)(text));
            let each = t0.elapsed().as_secs_f64().max(1e-7);
            let calls = ((0.5 / each) as usize).clamp(5, 20_000);
            let faults = sample::faults_per_call(
                || {
                    black_box((c.load)(black_box(text)));
                },
                3,
                calls,
            );
            Ok(vec![
                m.allocations as f64,
                m.peak as f64,
                m.peak_rounded as f64,
                m.kept as f64,
                faults,
            ])
        }
        "threads" => {
            let c = contender(krate)?;
            let threads: usize = args.get(3).and_then(|a| a.parse().ok()).ok_or("threads?")?;
            if !(c.accepts)(text) {
                return Err("rejects the input".into());
            }
            let tt = thread_timing(quick);
            let calls = sample::aggregate(
                threads,
                &text.to_string(),
                |s: &String| (c.load)(s).unwrap_or(0),
                tt.warm,
                tt.window,
            );
            Ok(vec![calls * text.len() as f64 / 1e6])
        }
        "shared" => {
            let c = contender(krate)?;
            let threads: usize = args.get(3).and_then(|a| a.parse().ok()).ok_or("threads?")?;
            let tt = thread_timing(quick);
            (c.shared)(text, threads, tt.warm, tt.window).map(|reads| vec![reads])
        }
        "typed" => {
            let want = crate::typed::load("forgo_lib_toml", input, text, true)?;
            if crate::typed::load(krate, input, text, true)? != want {
                return Err("wrong: reads different values than forgo_lib_toml".into());
            }
            let secs = sample::per_call(
                || {
                    black_box(crate::typed::load(krate, input, black_box(text), false).ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![text.len() as f64 / secs / 1e6])
        }
        "typed-memory" => {
            if !alloc::installed() {
                return Err("memory needs the measure-mem binary".into());
            }
            let (r, m) = alloc::measure(|| crate::typed::load(krate, input, text, false));
            r?;
            Ok(vec![
                m.allocations as f64,
                m.peak as f64,
                m.peak_rounded as f64,
                m.kept as f64,
            ])
        }
        "write" => write(krate, text, &t).map(|s| vec![s * 1e6]),
        "edit" => edit(krate, input, text, &t).map(|s| vec![s * 1e6]),
        other => Err(format!("no section {other}")),
    }
}

/// Seconds to write each crate's own tree of `text` back as TOML (the tree
/// is built beforehand).
fn write(krate: &str, text: &str, t: &Timing) -> Result<f64, String> {
    let time = |f: &mut dyn FnMut()| sample::per_call(f, t.warm, t.window);
    match krate {
        "forgo_lib_toml (Item)" => {
            let item = Document::parse(text).map_err(|e| e.to_string())?.to_item();
            item.to_toml_string().map_err(|e| e.to_string())?;
            Ok(time(&mut || {
                black_box(item.to_toml_string().ok());
            }))
        }
        "toml (Table)" => {
            let table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
            Ok(time(&mut || {
                black_box(toml::to_string(&table).ok());
            }))
        }
        "toml-spanner (Table)" => {
            let arena = toml_spanner::Arena::new();
            let doc = toml_spanner::parse(text, &arena).map_err(|e| e.to_string())?;
            toml_spanner::to_string(doc.table()).map_err(|e| e.to_string())?;
            Ok(time(&mut || {
                black_box(toml_spanner::to_string(doc.table()).ok());
            }))
        }
        "basic-toml (serde)" => {
            let v = basic_toml::from_str::<serde_json::Value>(text).map_err(|e| e.to_string())?;
            basic_toml::to_string(&v).map_err(|e| e.to_string())?;
            Ok(time(&mut || {
                black_box(basic_toml::to_string(&v).ok());
            }))
        }
        "toml_edit (as parsed)" => {
            let d = text
                .parse::<toml_edit::DocumentMut>()
                .map_err(|e| e.to_string())?;
            Ok(time(&mut || {
                black_box(d.to_string());
            }))
        }
        other => Err(format!("no writer {other}")),
    }
}

/// The edits: set `package.version` and add `dependencies.anyhow` in the
/// manifest; set the version of the 100th package of the lock file.
const LOCK_INDEX: usize = 100;

fn forgo_edit(input: &str, s: &str, opts: &ParseOptions) -> Result<String, String> {
    let mut d = Document::parse_with(s, opts).map_err(|e| e.to_string())?;
    if input == "manifest" {
        d.set(["package", "version"], "0.5.0")
            .map_err(|e| e.to_string())?;
        d.set(["dependencies", "anyhow"], "1")
            .map_err(|e| e.to_string())?;
    } else {
        d.set(
            [
                Seg::key("package"),
                Seg::Index(LOCK_INDEX),
                Seg::key("version"),
            ],
            "9.9.9",
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(d.to_string())
}

fn toml_edit_edit(input: &str, s: &str) -> Result<String, String> {
    let mut d = s
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| e.to_string())?;
    if input == "manifest" {
        d["package"]["version"] = toml_edit::value("0.5.0");
        d["dependencies"]["anyhow"] = toml_edit::value("1");
    } else {
        d["package"][LOCK_INDEX]["version"] = toml_edit::value("9.9.9");
    }
    Ok(d.to_string())
}

fn spanner_edit(input: &str, s: &str) -> Result<String, String> {
    let arena = toml_spanner::Arena::new();
    let doc = toml_spanner::parse(s, &arena).map_err(|e| e.to_string())?;
    let mut table = doc.table().clone_in(&arena);
    if input == "manifest" {
        let package = table
            .get_mut("package")
            .and_then(|p| p.as_table_mut())
            .ok_or("no package")?;
        *package.get_mut("version").ok_or("no version")? = toml_spanner::Item::string("0.5.0");
        let deps = table
            .get_mut("dependencies")
            .and_then(|d| d.as_table_mut())
            .ok_or("no dependencies")?;
        let key = toml_spanner::Key {
            name: "anyhow",
            span: toml_spanner::Span::default(),
        };
        deps.insert(key, toml_spanner::Item::string("1"), &arena);
    } else {
        let packages = table
            .get_mut("package")
            .and_then(|p| p.as_array_mut())
            .ok_or("no packages")?;
        let p = packages
            .get_mut(LOCK_INDEX)
            .and_then(|p| p.as_table_mut())
            .ok_or("no package")?;
        *p.get_mut("version").ok_or("no version")? = toml_spanner::Item::string("9.9.9");
    }
    toml_spanner::Formatting::preserved_from(&doc)
        .format(&table)
        .map_err(|e| e.to_string())
}

/// Seconds to parse, edit and write; the output must equal forgo's.
fn edit(krate: &str, input: &str, text: &str, t: &Timing) -> Result<f64, String> {
    let plain = ParseOptions::default();
    let for_editing = ParseOptions::default().for_editing();
    let want = forgo_edit(input, text, &plain)?;
    let f: Box<dyn Fn() -> Result<String, String>> = match krate {
        "forgo_lib_toml" => Box::new(|| forgo_edit(input, text, &plain)),
        "forgo_lib_toml (parsed for editing)" => Box::new(|| forgo_edit(input, text, &for_editing)),
        "toml-spanner" => Box::new(|| spanner_edit(input, text)),
        "toml_edit" => Box::new(|| toml_edit_edit(input, text)),
        other => return Err(format!("no editor {other}")),
    };
    if f()? != want {
        return Err("wrong: writes different text than forgo_lib_toml".into());
    }
    Ok(sample::per_call(
        || {
            black_box(f().ok());
        },
        t.warm,
        t.window,
    ))
}
