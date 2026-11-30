//! What the `measure` and `measure-mem` binaries do: one measurement of one
//! library on one input, in a fresh process, replied on stdout (see
//! `forgo_bench_harness::child`).
//!
//! `measure <section> <library> <input> [threads] [--quick]`

use crate::inputs::{Input, input};
use crate::libs::{EVENT_LIBS, LOAD_LIBS, LoadLib};
use forgo_bench_harness::sample;
use forgo_bench_harness::{alloc, child};
use std::hint::black_box;
use std::time::{Duration, Instant};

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

/// Which trees are `Sync`, decided by the compiler.
fn sync_report() {
    // `NotSync` supplies `SYNC = false` for a tree that isn't `Sync`.
    #[allow(unused_imports)]
    use forgo_bench_harness::sample::{IsSync, NotSync};
    println!(
        "forgo_lib_yaml Document: {}",
        IsSync::<forgo_lib_yaml::Document>::SYNC
    );
    println!("serde_yaml Value: {}", IsSync::<serde_yaml::Value>::SYNC);
    println!("yaml-rust2 Yaml: {}", IsSync::<yaml_rust2::Yaml>::SYNC);
    println!("saphyr Yaml: {}", IsSync::<saphyr::Yaml<'static>>::SYNC);
}

/// forgo_lib_yaml timed a second time, to check the measurement itself.
pub const AGAIN: &str = "forgo_lib_yaml (again)";

struct Timing {
    warm: Duration,
    window: Duration,
}

fn timing(quick: bool) -> Timing {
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

fn thread_timing(quick: bool) -> Timing {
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

fn load_lib(name: &str) -> Result<&'static LoadLib, String> {
    let name = if name == AGAIN {
        "forgo_lib_yaml"
    } else {
        name
    };
    LOAD_LIBS
        .iter()
        .find(|l| l.name == name)
        .ok_or_else(|| format!("no library {name}"))
}

/// Loads, checking the library saw every document.
fn checked(lib: &LoadLib, input: &Input) -> Result<usize, String> {
    let n = (lib.bench)(&input.text)?;
    if n == input.docs {
        Ok(n)
    } else {
        Err(format!("wrong: loaded {n} of {} documents", input.docs))
    }
}

fn run(args: &[String]) -> Result<Vec<f64>, String> {
    let [section, lib, name, ..] = args else {
        return Err("usage: measure <section> <library> <input> [threads] [--quick]".into());
    };
    let quick = args.iter().any(|a| a == "--quick");
    let t = timing(quick);
    let input = input(name).ok_or_else(|| format!("no input {name}"))?;
    let text: &str = &input.text;
    let mb = text.len() as f64 / 1e6;
    match section.as_str() {
        "events" => {
            let l = EVENT_LIBS
                .iter()
                .find(|l| l.name == lib.as_str())
                .ok_or_else(|| format!("no library {lib}"))?;
            (l.count)(text)?;
            let secs = sample::per_call(
                || {
                    black_box((l.count)(black_box(text)).ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![mb / secs])
        }
        "load" => {
            let l = load_lib(lib)?;
            checked(l, &input)?;
            let secs = sample::per_call(
                || {
                    black_box((l.bench)(black_box(text)).ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![mb / secs])
        }
        "latency" => {
            let l = load_lib(lib)?;
            checked(l, &input)?;
            let n = if quick { 5_000 } else { 50_000 };
            let lat = sample::latency(n, || {
                black_box((l.bench)(black_box(text)).ok());
            });
            Ok([lat.cold, lat.p50, lat.p90, lat.p99, lat.p999]
                .iter()
                .map(|s| s * 1e6)
                .collect())
        }
        "memory" => {
            if !alloc::installed() {
                return Err("memory needs the measure-mem binary".into());
            }
            let l = load_lib(lib)?;
            let (r, m) = alloc::measure(|| checked(l, &input));
            r?;
            if !m.checkpointed {
                return Err(
                    "its adapter doesn't record what the tree keeps (crate::libs::held)".into(),
                );
            }
            let t0 = Instant::now();
            black_box((l.bench)(text).ok());
            let each = t0.elapsed().as_secs_f64().max(1e-7);
            let calls = ((0.5 / each) as usize).clamp(3, 20_000);
            let faults = sample::faults_per_call(
                || {
                    black_box((l.bench)(black_box(text)).ok());
                },
                2,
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
        "emit" => {
            let l = load_lib(lib)?;
            if l.lossless {
                return Err("a lossless tree: it writes its source back (see write-back)".into());
            }
            let make = l.emitter.ok_or("no emitter")?;
            let e = make(text)?;
            let bytes = e()?;
            let secs = sample::per_call(
                || {
                    black_box(e().ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![bytes as f64 / 1e6 / secs])
        }
        "writeback" => {
            let e = if lib == "forgo_lib_yaml" {
                crate::libs::forgo::writer(text)?
            } else {
                let l = load_lib(lib)?;
                if !l.lossless {
                    return Err("not lossless".into());
                }
                (l.emitter.ok_or("no emitter")?)(text)?
            };
            let bytes = e()?;
            let secs = sample::per_call(
                || {
                    black_box(e().ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![bytes as f64 / 1e6 / secs])
        }
        "threads" => {
            let l = load_lib(lib)?;
            checked(l, &input)?;
            let threads: usize = args.get(3).and_then(|a| a.parse().ok()).ok_or("threads?")?;
            let tt = thread_timing(quick);
            let calls = sample::aggregate(
                threads,
                &input.text,
                |s: &String| (l.bench)(s).map_or(0, |n| n as u64),
                tt.warm,
                tt.window,
            );
            Ok(vec![calls * mb])
        }
        "shared" => {
            let threads: usize = args.get(3).and_then(|a| a.parse().ok()).ok_or("threads?")?;
            let tt = thread_timing(quick);
            shared(lib, text, threads, &tt).map(|r| vec![r])
        }
        "stream" => {
            // One stream parsed on several threads (forgo_lib_yaml only).
            if lib != "forgo_lib_yaml" {
                return Err("only forgo_lib_yaml parses one stream on several threads".into());
            }
            let threads: usize = args.get(3).and_then(|a| a.parse().ok()).ok_or("threads?")?;
            let options = forgo_lib_yaml::ParseOptions::default().with_threads(threads);
            let n = forgo_lib_yaml::Stream::parse_with(text, &options)
                .map_err(|e| e.to_string())?
                .len();
            if n != input.docs {
                return Err(format!("wrong: loaded {n} of {} documents", input.docs));
            }
            let secs = sample::per_call(
                || {
                    black_box(forgo_lib_yaml::Stream::parse_with(black_box(text), &options).ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![mb / secs])
        }
        "typed" => {
            let want = crate::typed::load("forgo_lib_yaml", name, text, true)?;
            if crate::typed::load(lib, name, text, true)? != want {
                return Err("wrong: reads different values than forgo_lib_yaml".into());
            }
            let secs = sample::per_call(
                || {
                    black_box(crate::typed::load(lib, name, black_box(text), false).ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![mb / secs])
        }
        "typed-memory" => {
            if !alloc::installed() {
                return Err("memory needs the measure-mem binary".into());
            }
            let (r, m) = alloc::measure(|| crate::typed::load(lib, name, text, false));
            r?;
            Ok(vec![
                m.allocations as f64,
                m.peak as f64,
                m.peak_rounded as f64,
                m.kept as f64,
            ])
        }
        "edit" => {
            let doc = crate::libs::edits::doc_index(name);
            let out = crate::libs::edits::edit(lib, text, doc)?;
            crate::libs::edits::check(text, &out, doc)?;
            let secs = sample::per_call(
                || {
                    black_box(crate::libs::edits::edit(lib, black_box(text), doc).ok());
                },
                t.warm,
                t.window,
            );
            Ok(vec![secs * 1e6])
        }
        other => Err(format!("no section {other}")),
    }
}

// ---------------------------------------------------------------------------
// One document read from many threads
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Sum(u64);

impl Sum {
    fn add(&mut self, x: u64) {
        self.0 = self.0.rotate_left(5) ^ x;
    }
    fn str(&mut self, s: &str) {
        self.add(s.len() as u64);
        self.add(u64::from(s.as_bytes().first().copied().unwrap_or(0)));
    }
}

fn walk_forgo(e: &forgo_lib_yaml::Elem, s: &mut Sum) {
    use forgo_lib_yaml::{MapKey, Node, Scalar};
    match e.node() {
        Node::Scalar(Scalar::Str(x)) => s.str(x),
        Node::Scalar(Scalar::Num { text }) => s.str(text),
        Node::Scalar(Scalar::Bool(b)) => s.add(u64::from(*b)),
        Node::Scalar(Scalar::Null) => s.add(1),
        Node::Alias(a) => s.str(a),
        Node::Seq(items) => items.iter().for_each(|i| walk_forgo(i, s)),
        Node::Map(entries) => entries.iter().for_each(|(k, v)| {
            match k {
                MapKey::Str(k) => s.str(k),
                MapKey::Complex(k) => walk_forgo(k, s),
            }
            walk_forgo(v, s)
        }),
    }
}

fn walk_serde_yaml(v: &serde_yaml::Value, s: &mut Sum) {
    use serde_yaml::Value as V;
    match v {
        V::Null => s.add(1),
        V::Bool(b) => s.add(u64::from(*b)),
        V::Number(n) => s.add(
            n.as_i64()
                .map_or_else(|| n.as_f64().unwrap_or(0.0).to_bits(), |i| i as u64),
        ),
        V::String(x) => s.str(x),
        V::Sequence(items) => items.iter().for_each(|i| walk_serde_yaml(i, s)),
        V::Mapping(m) => m.iter().for_each(|(k, v)| {
            walk_serde_yaml(k, s);
            walk_serde_yaml(v, s)
        }),
        V::Tagged(t) => walk_serde_yaml(&t.value, s),
    }
}

fn walk_yaml_rust2(v: &yaml_rust2::Yaml, s: &mut Sum) {
    use yaml_rust2::Yaml as Y;
    match v {
        Y::Real(x) | Y::String(x) => s.str(x),
        Y::Integer(i) => s.add(*i as u64),
        Y::Boolean(b) => s.add(u64::from(*b)),
        Y::Array(items) => items.iter().for_each(|i| walk_yaml_rust2(i, s)),
        Y::Hash(h) => h.iter().for_each(|(k, v)| {
            walk_yaml_rust2(k, s);
            walk_yaml_rust2(v, s)
        }),
        Y::Alias(a) => s.add(*a as u64),
        Y::Null | Y::BadValue => s.add(1),
    }
}

/// Libraries whose tree is read value by value here.
pub const SHARED: &[&str] = &["forgo_lib_yaml", "serde_yaml", "yaml-rust2"];

fn shared(lib: &str, text: &str, threads: usize, t: &Timing) -> Result<f64, String> {
    match lib {
        "forgo_lib_yaml" => {
            let docs = forgo_lib_yaml::Stream::parse(text).map_err(|e| e.to_string())?;
            Ok(sample::shared(
                threads,
                &docs,
                |docs: &forgo_lib_yaml::Stream| {
                    let mut sum = Sum::default();
                    docs.iter()
                        .for_each(|d| walk_forgo(d.root().elem(), &mut sum));
                    sum.0
                },
                t.warm,
                t.window,
            ))
        }
        "serde_yaml" => {
            use serde::Deserialize as _;
            let docs: Vec<serde_yaml::Value> = serde_yaml::Deserializer::from_str(text)
                .map(serde_yaml::Value::deserialize)
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?;
            Ok(sample::shared(
                threads,
                &docs,
                |docs: &Vec<serde_yaml::Value>| {
                    let mut sum = Sum::default();
                    docs.iter().for_each(|d| walk_serde_yaml(d, &mut sum));
                    sum.0
                },
                t.warm,
                t.window,
            ))
        }
        "yaml-rust2" => {
            let docs = yaml_rust2::YamlLoader::load_from_str(text).map_err(|e| e.to_string())?;
            Ok(sample::shared(
                threads,
                &docs,
                |docs: &Vec<yaml_rust2::Yaml>| {
                    let mut sum = Sum::default();
                    docs.iter().for_each(|d| walk_yaml_rust2(d, &mut sum));
                    sum.0
                },
                t.warm,
                t.window,
            ))
        }
        other => Err(format!("{other}: its tree isn't read value by value here")),
    }
}
