//! What the `measure` and `measure-mem` binaries do: one measurement of one
//! crate on one input, in a fresh process, replied on stdout (see
//! `forgo_bench_harness::child`).
//!
//! `measure <section> <crate> <input> [threads] [--quick]`

use crate::typed::Typed;
use crate::{CONTENDERS, Contender, Sum};
use forgo_bench_harness::sample::{self, IsSync};
use forgo_bench_harness::{alloc, child};
use forgo_lib_json::{Document, Lines, ParseOptions};
use std::hint::black_box;
use std::time::Duration;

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
    println!("forgo_lib_json Document: {}", IsSync::<Document>::SYNC);
    println!("serde_json Value: {}", IsSync::<serde_json::Value>::SYNC);
    println!(
        "simd-json OwnedValue: {}",
        IsSync::<simd_json::OwnedValue>::SYNC
    );
    println!("sonic-rs Value: {}", IsSync::<sonic_rs::Value>::SYNC);
    println!(
        "jiter JsonValue: {}",
        IsSync::<jiter::JsonValue<'static>>::SYNC
    );
    println!("json JsonValue: {}", IsSync::<json::JsonValue>::SYNC);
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
pub const AGAIN: &str = "forgo_lib_json (again)";

fn contender(name: &str) -> Result<&'static Contender, String> {
    let name = if name == AGAIN {
        "forgo_lib_json"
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
            // The values with every float correctly rounded (std's parse):
            // serde_json's default parse rounds some to a neighbor.
            let want = crate::typed::load("forgo_lib_json", input, text, true)?;
            if crate::typed::load(krate, input, text, true)? != want {
                return Err("wrong: reads different values (floats not correctly rounded)".into());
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
        "write" | "write-tree" => write(krate, input, text, &t).map(|mbps| vec![mbps]),
        "edit" => edit(krate, input, text, &t).map(|s| vec![s * 1e6]),
        "jsonc" => jsonc(krate, text, &t).map(|mbps| vec![mbps]),
        "lines" => lines(krate, text, &t).map(|mbps| vec![mbps]),
        other => Err(format!("no section {other}")),
    }
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// The writers through serde, from the typed values.
pub const WRITERS: &[&str] = &[
    "forgo_lib_json (serde)",
    "serde_json (serde)",
    "simd-json (serde)",
    "sonic-rs (serde)",
];

/// The writers of each crate's own tree.
pub const TREE_WRITERS: &[&str] = &[
    "forgo_lib_json (Document)",
    "serde_json (Value)",
    "simd-json (OwnedValue)",
    "sonic-rs (Value)",
    "json (JsonValue)",
];

/// Serialize the typed value of `input` with `krate`'s serde serializer.
fn serialize(krate: &str, value: &Typed) -> Result<String, String> {
    fn go<T: serde::Serialize>(krate: &str, v: &T) -> Result<String, String> {
        match krate {
            "forgo_lib_json (serde)" => forgo_lib_json::to_string(v).map_err(|e| e.to_string()),
            "serde_json (serde)" => serde_json::to_string(v).map_err(|e| e.to_string()),
            "simd-json (serde)" => simd_json::serde::to_string(v).map_err(|e| e.to_string()),
            "sonic-rs (serde)" => sonic_rs::to_string(v).map_err(|e| e.to_string()),
            other => Err(format!("no serde writer {other}")),
        }
    }
    match value {
        Typed::Twitter(v) => go(krate, v),
        Typed::Citm(v) => go(krate, v),
        Typed::Canada(v) => go(krate, v),
    }
}

/// MB/s of JSON written by `krate` from its value of `input` (built
/// beforehand); the output must read back as the same JSON.
fn write(krate: &str, input: &str, text: &str, t: &Timing) -> Result<f64, String> {
    let time = |f: &mut dyn FnMut() -> usize| -> f64 {
        let len = f();
        let secs = sample::per_call(
            || {
                black_box(f());
            },
            t.warm,
            t.window,
        );
        len as f64 / secs / 1e6
    };
    // The output must read back as the same values as `want`.
    let check = |out: &str, want: &Document| -> Result<(), String> {
        let got = Document::parse(out).map_err(|e| format!("wrong: writes invalid JSON: {e}"))?;
        if &got != want {
            return Err("wrong: writes different values".into());
        }
        Ok(())
    };
    if krate.ends_with("(serde)") {
        let value = crate::typed::value(input)?;
        let want = Document::parse(&serialize("serde_json (serde)", &value)?)
            .map_err(|e| e.to_string())?;
        check(&serialize(krate, &value)?, &want)?;
        return Ok(time(&mut || {
            serialize(krate, &value).map_or(0, |s| s.len())
        }));
    }
    let want = Document::parse(text).map_err(|e| e.to_string())?;
    match krate {
        "forgo_lib_json (Document)" => {
            check(&want.root().to_string(), &want)?;
            Ok(time(&mut || want.root().to_string().len()))
        }
        "serde_json (Value)" => {
            let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
            check(&v.to_string(), &want)?;
            Ok(time(&mut || v.to_string().len()))
        }
        "simd-json (OwnedValue)" => {
            use simd_json::prelude::Writable;
            let mut bytes = text.as_bytes().to_vec();
            let v = simd_json::to_owned_value(&mut bytes).map_err(|e| e.to_string())?;
            check(&v.encode(), &want)?;
            Ok(time(&mut || v.encode().len()))
        }
        "sonic-rs (Value)" => {
            let v: sonic_rs::Value = sonic_rs::from_str(text).map_err(|e| e.to_string())?;
            let out = sonic_rs::to_string(&v).map_err(|e| e.to_string())?;
            check(&out, &want)?;
            Ok(time(&mut || sonic_rs::to_string(&v).map_or(0, |s| s.len())))
        }
        "json (JsonValue)" => {
            let v = json::parse(text).map_err(|e| e.to_string())?;
            check(&v.dump(), &want)?;
            Ok(time(&mut || v.dump().len()))
        }
        other => Err(format!("no writer {other}")),
    }
}

// ---------------------------------------------------------------------------
// Editing
// ---------------------------------------------------------------------------

/// The crates that edit JSON keeping its layout.
pub const EDITORS: &[&str] = &["forgo_lib_json", "jsonc-parser (CST)"];

fn forgo_edit(input: &str, text: &str) -> Result<String, String> {
    let e = |e: forgo_lib_json::Error| e.to_string();
    if input == "package.json" {
        let mut d = Document::parse(text).map_err(e)?;
        d.set("version", "0.5.0").map_err(e)?;
        d.set(["dependencies", "anyhow"], "^1.0.0").map_err(e)?;
        Ok(d.to_string())
    } else {
        let mut d = Document::parse_jsonc(text).map_err(e)?;
        d.set("compilerOptions.strict", false).map_err(e)?;
        d.set("compilerOptions.noEmit", true).map_err(e)?;
        Ok(d.to_string())
    }
}

fn cst_edit(input: &str, text: &str) -> Result<String, String> {
    use jsonc_parser::cst::CstRootNode;
    use jsonc_parser::json;
    let root = CstRootNode::parse(text, &jsonc_parser::ParseOptions::default())
        .map_err(|e| e.to_string())?;
    let obj = root.object_value_or_set();
    if input == "package.json" {
        obj.get("version")
            .ok_or("no version")?
            .set_value(json!("0.5.0"));
        obj.object_value_or_set("dependencies")
            .append("anyhow", json!("^1.0.0"));
    } else {
        let options = obj.object_value_or_set("compilerOptions");
        options
            .get("strict")
            .ok_or("no strict")?
            .set_value(json!(false));
        options.append("noEmit", json!(true));
    }
    Ok(root.to_string())
}

/// The comments of `text` (JSONC), as written.
fn comments(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    while i < b.len() {
        match (b[i], in_string) {
            (b'"', _) => in_string = !in_string,
            (b'\\', true) => i += 1,
            (b'/', false) if b.get(i + 1) == Some(&b'/') => {
                let end = text[i..].find('\n').map_or(text.len(), |n| i + n);
                out.push(&text[i..end]);
                i = end;
                continue;
            }
            (b'/', false) if b.get(i + 1) == Some(&b'*') => {
                let end = text[i + 2..]
                    .find("*/")
                    .map_or(text.len(), |n| i + 2 + n + 2);
                out.push(&text[i..end]);
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Seconds to parse, edit and write. The output must hold the same values
/// as forgo_lib_json's, and every comment of the input.
fn edit(krate: &str, input: &str, text: &str, t: &Timing) -> Result<f64, String> {
    let f: fn(&str, &str) -> Result<String, String> = match krate {
        "forgo_lib_json" => forgo_edit,
        "jsonc-parser (CST)" => cst_edit,
        other => return Err(format!("no editor {other}")),
    };
    let want = Document::parse_jsonc(&forgo_edit(input, text)?).map_err(|e| e.to_string())?;
    let out = f(input, text)?;
    let got =
        Document::parse_jsonc(&out).map_err(|e| format!("wrong: writes invalid JSONC: {e}"))?;
    if got != want {
        return Err("wrong: the edited values differ from forgo_lib_json's".into());
    }
    if comments(&out) != comments(text) {
        return Err("wrong: loses or changes comments".into());
    }
    Ok(sample::per_call(
        || {
            black_box(f(input, text).ok());
        },
        t.warm,
        t.window,
    ))
}

// ---------------------------------------------------------------------------
// JSONC and JSON Lines
// ---------------------------------------------------------------------------

/// The crates that read JSONC.
pub const JSONC: &[&str] = &["forgo_lib_json", "jsonc-parser"];

fn walk_jsonc(v: &jsonc_parser::JsonValue<'_>, s: &mut Sum) {
    use jsonc_parser::JsonValue as V;
    match v {
        V::Null => s.add(0),
        V::Boolean(b) => s.add(*b as u64),
        V::Number(n) => {
            let f: f64 = n.parse().unwrap_or(f64::NAN);
            s.int_or_float(n.parse::<i64>().ok(), f)
        }
        V::String(x) => s.str(x),
        V::Array(a) => a.iter().for_each(|v| walk_jsonc(v, s)),
        V::Object(o) => o.clone().into_iter().for_each(|(k, v)| {
            s.str(&k);
            walk_jsonc(&v, s)
        }),
    }
}

/// MB/s parsing JSONC and reading every value.
fn jsonc(krate: &str, text: &str, t: &Timing) -> Result<f64, String> {
    let f: fn(&str) -> Option<u64> = match krate {
        "forgo_lib_json" => |s| {
            let d = Document::parse_jsonc(s).ok()?;
            let mut sum = Sum::default();
            crate::walk_forgo(d.root(), &mut sum);
            Some(sum.value())
        },
        "jsonc-parser" => |s| {
            let v =
                jsonc_parser::parse_to_value(s, &jsonc_parser::ParseOptions::default()).ok()??;
            let mut sum = Sum::default();
            walk_jsonc(&v, &mut sum);
            Some(sum.value())
        },
        other => return Err(format!("no JSONC reader {other}")),
    };
    let want = (|s: &str| {
        let d = Document::parse_jsonc(s).ok()?;
        let mut sum = Sum::default();
        crate::walk_forgo(d.root(), &mut sum);
        Some(sum.value())
    })(text);
    let got = f(text);
    if got.is_none() {
        return Err("rejects the input".into());
    }
    if got != want {
        return Err("wrong: reads different values than forgo_lib_json".into());
    }
    let secs = sample::per_call(
        || {
            black_box(f(black_box(text)));
        },
        t.warm,
        t.window,
    );
    Ok(text.len() as f64 / secs / 1e6)
}

/// The JSON Lines readers.
pub const LINE_READERS: &[&str] = &[
    "forgo_lib_json (Lines)",
    "forgo_lib_json (Lines, every core)",
    "forgo_lib_json (reader)",
    "serde_json (StreamDeserializer)",
    "simd-json (per line)",
    "sonic-rs (per line)",
];

/// MB/s reading every value of every line.
fn lines(krate: &str, text: &str, t: &Timing) -> Result<f64, String> {
    let f: fn(&str) -> Option<u64> = match krate {
        "forgo_lib_json (Lines)" => |s| {
            let l = Lines::parse(s).ok()?;
            let mut sum = Sum::default();
            l.iter().for_each(|v| crate::walk_forgo(v, &mut sum));
            Some(sum.value())
        },
        "forgo_lib_json (Lines, every core)" => |s| {
            let l = Lines::parse_with(s, &ParseOptions::default().with_threads(0)).ok()?;
            let mut sum = Sum::default();
            l.iter().for_each(|v| crate::walk_forgo(v, &mut sum));
            Some(sum.value())
        },
        "forgo_lib_json (reader)" => |s| {
            let mut sum = Sum::default();
            for d in Lines::reader(s.as_bytes()) {
                crate::walk_forgo(d.ok()?.root(), &mut sum);
            }
            Some(sum.value())
        },
        "serde_json (StreamDeserializer)" => |s| {
            let mut sum = Sum::default();
            for v in serde_json::Deserializer::from_str(s).into_iter::<serde_json::Value>() {
                crate::walk_serde_json(&v.ok()?, &mut sum);
            }
            Some(sum.value())
        },
        "simd-json (per line)" => |s| {
            let mut sum = Sum::default();
            let mut buf = Vec::new();
            for line in s.lines() {
                buf.clear();
                buf.extend_from_slice(line.as_bytes());
                let v = simd_json::to_borrowed_value(&mut buf).ok()?;
                crate::walk_simd_borrowed(&v, &mut sum);
            }
            Some(sum.value())
        },
        "sonic-rs (per line)" => |s| {
            let mut sum = Sum::default();
            for line in s.lines() {
                let v: sonic_rs::Value = sonic_rs::from_str(line).ok()?;
                crate::walk_sonic(&v, &mut sum);
            }
            Some(sum.value())
        },
        other => return Err(format!("no JSON Lines reader {other}")),
    };
    let got = f(text).ok_or("rejects the input")?;
    if krate.starts_with("serde_json") {
        // Its objects keep their keys sorted: compare the values written
        // back, in any order.
        let want = Lines::parse(text).map_err(|e| e.to_string())?;
        let mut n = 0;
        for (v, w) in serde_json::Deserializer::from_str(text)
            .into_iter::<serde_json::Value>()
            .zip(want.iter())
        {
            let v = v.map_err(|e| e.to_string())?;
            if Document::parse(&v.to_string())
                .map_err(|e| e.to_string())?
                .root()
                != w
            {
                return Err("wrong: reads different values than forgo_lib_json".into());
            }
            n += 1;
        }
        if n != want.len() {
            return Err("wrong: reads a different number of values".into());
        }
    } else if Some(got) != (LINES_WANT)(text) {
        return Err("wrong: reads different values than forgo_lib_json".into());
    }
    let secs = sample::per_call(
        || {
            black_box(f(black_box(text)));
        },
        t.warm,
        t.window,
    );
    Ok(text.len() as f64 / secs / 1e6)
}

/// What every JSON Lines reader must read.
const LINES_WANT: fn(&str) -> Option<u64> = |s| {
    let l = Lines::parse(s).ok()?;
    let mut sum = Sum::default();
    l.iter().for_each(|v| crate::walk_forgo(v, &mut sum));
    Some(sum.value())
};
