//! Inputs, contenders and measurements for the JSON benchmarks.

pub mod measure;
pub mod typed;

use std::time::Duration;

/// The benchmark inputs: name, and what it is.
pub const INPUTS: &[(&str, &str)] = &[
    (
        "twitter.json",
        "tweets: objects, many strings, much non-ASCII (real)",
    ),
    (
        "citm_catalog.json",
        "an event catalog: objects and integers, much indentation (real)",
    ),
    ("canada.json", "a country's border: floats (real)"),
    ("records 5 MB", "an array of small records (generated)"),
    ("pretty 2 MB", "the same, indented (generated)"),
    ("package.json 1 KB", "a small package manifest"),
];

/// A real input fetched by `scripts/fetch-inputs.sh`.
pub fn real(file: &str) -> Result<String, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("inputs")
        .join(file);
    std::fs::read_to_string(&path)
        .map_err(|e| format!("{}: {e} (run scripts/fetch-inputs.sh)", path.display()))
}

/// An input's text, by name.
pub fn input_text(name: &str) -> Result<String, String> {
    match name {
        "twitter.json" | "citm_catalog.json" | "canada.json" => real(name),
        "records 5 MB" => Ok(records(5 * 1024 * 1024, false)),
        "pretty 2 MB" => Ok(records(2 * 1024 * 1024, true)),
        "package.json 1 KB" | "package.json" => Ok(PACKAGE.to_string()),
        "tsconfig.json" => Ok(TSCONFIG.to_string()),
        "settings 100 KB (JSONC)" => Ok(settings(100 * 1024)),
        "log 20 MB (JSONL)" => Ok(log(20 * 1024 * 1024)),
        other => Err(format!("no input {other}")),
    }
}

/// An array of small records of every kind of value, about `bytes` long;
/// one record per line and indented, if `pretty`.
pub fn records(bytes: usize, pretty: bool) -> String {
    let mut s = String::from("[");
    let mut i = 0usize;
    while s.len() < bytes {
        if i > 0 {
            s.push(',');
        }
        let (nl, ind, sp) = if pretty {
            ("\n", "  ", " ")
        } else {
            ("", "", "")
        };
        s.push_str(&format!(
            "{nl}{ind}{{{nl}{ind}{ind}\"id\":{sp}{i},{nl}{ind}{ind}\"name\":{sp}\"user {i} \\u00e9\",{nl}{ind}{ind}\"email\":{sp}\"user{i}@example.com\",{nl}{ind}{ind}\"text\":{sp}\"Lorem ipsum dolor sit amet, \\\"quoted\\\" {i}\",{nl}{ind}{ind}\"score\":{sp}{}.{},{nl}{ind}{ind}\"tags\":{sp}[\"a\",{sp}\"bb\",{sp}\"ccc\"],{nl}{ind}{ind}\"active\":{sp}{},{nl}{ind}{ind}\"parent\":{sp}null,{nl}{ind}{ind}\"point\":{sp}{{\"x\":{sp}{},{sp}\"y\":{sp}-{}}}{nl}{ind}}}",
            i % 1000,
            i % 97,
            i.is_multiple_of(2),
            i % 360,
            i % 180,
        ));
        i += 1;
    }
    s.push_str(if pretty { "\n]\n" } else { "]" });
    s
}

/// A JSON Lines log of about `bytes`.
pub fn log(bytes: usize) -> String {
    let mut s = String::new();
    let mut i = 0usize;
    while s.len() < bytes {
        s.push_str(&format!(
            "{{\"ts\":\"2026-12-12T10:{:02}:{:02}.{:03}Z\",\"level\":\"{}\",\"msg\":\"request {i} served\",\"ms\":{},\"path\":\"/api/v1/items/{}\",\"status\":{},\"tags\":[\"web\",\"eu-west\"]}}\n",
            i / 60 % 60,
            i % 60,
            i % 1000,
            if i.is_multiple_of(10) { "warn" } else { "info" },
            i % 997,
            i % 5003,
            if i.is_multiple_of(50) { 500 } else { 200 },
        ));
        i += 1;
    }
    s
}

/// A VS Code settings file of about `bytes`: comments and trailing commas.
pub fn settings(bytes: usize) -> String {
    let mut s = String::from("{\n  // Settings, generated.\n");
    let mut i = 0usize;
    while s.len() < bytes {
        s.push_str(&format!(
            "  // Section {i}.\n  \"editor.option{i}\": {},\n  \"files.exclude{i}\": {{\n    \"**/.git\": true, /* hidden */\n    \"**/node_modules\": {},\n  }},\n  \"search.paths{i}\": [\"src/{i}\", \"lib\",],\n",
            i % 120,
            i.is_multiple_of(2)
        ));
        i += 1;
    }
    s.push_str("}\n");
    s
}

/// A small package manifest (about 1 KiB).
pub const PACKAGE: &str = r#"{
  "name": "demo",
  "version": "0.4.2",
  "description": "A small package with a typical manifest.",
  "license": "MIT",
  "private": true,
  "type": "module",
  "main": "dist/index.js",
  "types": "dist/index.d.ts",
  "files": ["dist", "README.md"],
  "scripts": {
    "build": "tsc -p .",
    "test": "vitest run",
    "lint": "eslint . --max-warnings 0",
    "format": "prettier --write ."
  },
  "engines": {"node": ">=20"},
  "dependencies": {
    "fastify": "^5.1.0",
    "zod": "^3.23.8",
    "pino": "^9.5.0"
  },
  "devDependencies": {
    "@types/node": "^22.10.1",
    "eslint": "^9.16.0",
    "prettier": "^3.4.2",
    "typescript": "^5.7.2",
    "vitest": "^2.1.8"
  },
  "repository": {"type": "git", "url": "https://github.com/example/demo"},
  "keywords": ["demo", "example", "json"]
}
"#;

/// A tsconfig.json with comments and trailing commas (JSONC).
pub const TSCONFIG: &str = r#"{
  // Visit https://aka.ms/tsconfig to read more about this file.
  "compilerOptions": {
    /* Language and Environment */
    "target": "es2022",                  /* Set the JavaScript language version. */
    "lib": ["es2022", "dom"],            /* Library files to include. */
    // "jsx": "preserve",                /* How JSX is emitted. */

    /* Modules */
    "module": "nodenext",                /* Specify what module code is generated. */
    "moduleResolution": "nodenext",      /* How modules are found. */
    "resolveJsonModule": true,

    /* Emit */
    "declaration": true,
    "sourceMap": true,
    "outDir": "./dist",

    /* Type Checking */
    "strict": true,                      /* Enable all strict type-checking options. */
    "noUncheckedIndexedAccess": true,
    "skipLibCheck": true,                /* Skip type checking all .d.ts files. */
  },
  "include": ["src/**/*.ts",],
  "exclude": ["node_modules", "dist"],
}
"#;

// ---------------------------------------------------------------------------
// The crates compared
// ---------------------------------------------------------------------------

/// A JSON crate under comparison.
pub struct Contender {
    pub name: &'static str,
    pub version: &'static str,
    /// What its parser produces.
    pub produces: &'static str,
    /// Whether it accepts the document.
    pub accepts: fn(&str) -> bool,
    /// Parse and read every value; a number that depends on all of them,
    /// or `None` if the document is rejected.
    pub load: fn(&str) -> Option<u64>,
    /// Parse, and while holding the result call
    /// `forgo_bench_harness::alloc::checkpoint` (to count what it keeps);
    /// whether the document was accepted.
    pub hold: fn(&str) -> bool,
    /// Parse once, then read every value from `threads` threads at once,
    /// over a window after a warm-up: reads per second, or why not.
    pub shared: fn(&'static str, usize, Duration, Duration) -> Result<f64, String>,
}

/// Reads of one document from many threads (it must be `Sync`).
fn reads<D: Sync>(
    doc: &D,
    walk: fn(&D) -> u64,
    threads: usize,
    warm: Duration,
    window: Duration,
) -> f64 {
    forgo_bench_harness::sample::shared(threads, doc, walk, warm, window)
}

/// Holds a parse result while recording what it keeps.
fn held<T>(result: Option<T>) -> bool {
    match result {
        Some(r) => {
            forgo_bench_harness::alloc::checkpoint();
            std::hint::black_box(&r);
            true
        }
        None => false,
    }
}

/// Folds what a walk reads into one number, so nothing is optimized away.
#[derive(Default)]
pub struct Sum(u64);

impl Sum {
    /// The number read.
    pub fn value(&self) -> u64 {
        self.0
    }
    pub fn add(&mut self, x: u64) {
        self.0 = self.0.rotate_left(5) ^ x;
    }
    pub fn str(&mut self, s: &str) {
        self.add(s.len() as u64);
        self.add(s.as_bytes().first().copied().unwrap_or(0) as u64);
    }
    /// A number: as an `i64` if it is an integer that fits, else its
    /// `f64`'s bits, so every crate reads the same.
    pub fn int_or_float(&mut self, i: Option<i64>, f: f64) {
        match i {
            Some(i) => self.add(i as u64),
            None => self.add(f.to_bits()),
        }
    }
}

pub fn walk_forgo(v: forgo_lib_json::Value<'_>, s: &mut Sum) {
    use forgo_lib_json::Value as V;
    match v {
        V::Null => s.add(0),
        V::Bool(b) => s.add(b as u64),
        V::Number(n) => s.int_or_float(n.as_i64(), n.as_f64()),
        V::String(x) => s.str(x),
        V::Array(a) => a.iter().for_each(|v| walk_forgo(v, s)),
        V::Object(o) => o.iter().for_each(|(k, v)| {
            s.str(k);
            walk_forgo(v, s)
        }),
    }
}

pub fn walk_serde_json(v: &serde_json::Value, s: &mut Sum) {
    use serde_json::Value as V;
    match v {
        V::Null => s.add(0),
        V::Bool(b) => s.add(*b as u64),
        V::Number(n) => s.int_or_float(n.as_i64(), n.as_f64().unwrap_or(f64::NAN)),
        V::String(x) => s.str(x),
        V::Array(a) => a.iter().for_each(|v| walk_serde_json(v, s)),
        V::Object(o) => o.iter().for_each(|(k, v)| {
            s.str(k);
            walk_serde_json(v, s)
        }),
    }
}

fn walk_simd_static(n: &simd_json::StaticNode, s: &mut Sum) {
    use simd_json::StaticNode as N;
    match n {
        N::Null => s.add(0),
        N::Bool(b) => s.add(*b as u64),
        N::I64(i) => s.add(*i as u64),
        N::U64(u) => match i64::try_from(*u) {
            Ok(i) => s.add(i as u64),
            Err(_) => s.add((*u as f64).to_bits()),
        },
        N::F64(f) => s.add(f.to_bits()),
    }
}

pub fn walk_simd_owned(v: &simd_json::OwnedValue, s: &mut Sum) {
    use simd_json::OwnedValue as V;
    match v {
        V::Static(n) => walk_simd_static(n, s),
        V::String(x) => s.str(x),
        V::Array(a) => a.iter().for_each(|v| walk_simd_owned(v, s)),
        V::Object(o) => o.iter().for_each(|(k, v)| {
            s.str(k);
            walk_simd_owned(v, s)
        }),
    }
}

pub fn walk_simd_borrowed(v: &simd_json::BorrowedValue<'_>, s: &mut Sum) {
    use simd_json::BorrowedValue as V;
    match v {
        V::Static(n) => walk_simd_static(n, s),
        V::String(x) => s.str(x),
        V::Array(a) => a.iter().for_each(|v| walk_simd_borrowed(v, s)),
        V::Object(o) => o.iter().for_each(|(k, v)| {
            s.str(k);
            walk_simd_borrowed(v, s)
        }),
    }
}

pub fn walk_sonic(v: &sonic_rs::Value, s: &mut Sum) {
    use sonic_rs::{JsonContainerTrait, JsonType, JsonValueTrait};
    match v.get_type() {
        JsonType::Null => s.add(0),
        JsonType::Boolean => s.add(v.as_bool().unwrap_or(false) as u64),
        JsonType::Number => s.int_or_float(v.as_i64(), v.as_f64().unwrap_or(f64::NAN)),
        JsonType::String => s.str(v.as_str().unwrap_or("")),
        JsonType::Array => {
            if let Some(a) = v.as_array() {
                a.iter().for_each(|v| walk_sonic(v, s));
            }
        }
        JsonType::Object => {
            if let Some(o) = v.as_object() {
                o.iter().for_each(|(k, v)| {
                    s.str(k);
                    walk_sonic(v, s)
                });
            }
        }
    }
}

pub fn walk_json(v: &json::JsonValue, s: &mut Sum) {
    use json::JsonValue as V;
    match v {
        V::Null => s.add(0),
        V::Boolean(b) => s.add(*b as u64),
        V::Number(n) => {
            let f: f64 = (*n).into();
            let i: Option<i64> = (*n).try_into().ok();
            // `json` reads integers as an f64's mantissa and exponent: as
            // an integer only where that is exact.
            s.int_or_float(i.filter(|i| *i as f64 == f), f)
        }
        V::Short(x) => s.str(x.as_str()),
        V::String(x) => s.str(x),
        V::Array(a) => a.iter().for_each(|v| walk_json(v, s)),
        V::Object(o) => o.iter().for_each(|(k, v)| {
            s.str(k);
            walk_json(v, s)
        }),
    }
}

pub fn walk_jiter(v: &jiter::JsonValue<'_>, s: &mut Sum) {
    use jiter::JsonValue as V;
    match v {
        V::Null => s.add(0),
        V::Bool(b) => s.add(*b as u64),
        V::Int(i) => s.add(*i as u64),
        V::BigInt(b) => s.add(b.to_string().parse::<f64>().unwrap_or(f64::NAN).to_bits()),
        V::Float(f) => s.add(f.to_bits()),
        V::Str(x) => s.str(x),
        V::Array(a) => a.iter().for_each(|v| walk_jiter(v, s)),
        V::Object(o) => o.iter().for_each(|(k, v)| {
            s.str(k);
            walk_jiter(v, s)
        }),
    }
}

fn simd_owned(s: &str) -> Option<simd_json::OwnedValue> {
    let mut bytes = s.as_bytes().to_vec();
    simd_json::to_owned_value(&mut bytes).ok()
}

pub const CONTENDERS: &[Contender] = &[
    Contender {
        name: "forgo_lib_json",
        version: "0.0.0",
        produces: "document with views",
        accepts: |s| forgo_lib_json::Document::parse(s).is_ok(),
        load: |s| {
            let doc = forgo_lib_json::Document::parse(s).ok()?;
            let mut sum = Sum::default();
            walk_forgo(doc.root(), &mut sum);
            Some(sum.0)
        },
        hold: |s| held(forgo_lib_json::Document::parse(s).ok()),
        shared: |s, threads, warm, window| {
            let doc = forgo_lib_json::Document::parse(s).map_err(|e| e.to_string())?;
            Ok(reads(
                &doc,
                |d| {
                    let mut sum = Sum::default();
                    walk_forgo(d.root(), &mut sum);
                    sum.0
                },
                threads,
                warm,
                window,
            ))
        },
    },
    Contender {
        name: "serde_json (Value)",
        version: "1.0.157",
        produces: "owned tree",
        accepts: |s| serde_json::from_str::<serde_json::Value>(s).is_ok(),
        load: |s| {
            let v: serde_json::Value = serde_json::from_str(s).ok()?;
            let mut sum = Sum::default();
            walk_serde_json(&v, &mut sum);
            Some(sum.0)
        },
        hold: |s| held(serde_json::from_str::<serde_json::Value>(s).ok()),
        shared: |s, threads, warm, window| {
            let v: serde_json::Value = serde_json::from_str(s).map_err(|e| e.to_string())?;
            Ok(reads(
                &v,
                |v| {
                    let mut sum = Sum::default();
                    walk_serde_json(v, &mut sum);
                    sum.0
                },
                threads,
                warm,
                window,
            ))
        },
    },
    Contender {
        name: "simd-json (OwnedValue)",
        version: "0.19.0",
        produces: "owned tree (parses a mutable copy, `unsafe`, SIMD)",
        accepts: |s| simd_owned(s).is_some(),
        load: |s| {
            let v = simd_owned(s)?;
            let mut sum = Sum::default();
            walk_simd_owned(&v, &mut sum);
            Some(sum.0)
        },
        hold: |s| held(simd_owned(s)),
        shared: |s, threads, warm, window| {
            let v = simd_owned(s).ok_or("rejects the input")?;
            Ok(reads(
                &v,
                |v| {
                    let mut sum = Sum::default();
                    walk_simd_owned(v, &mut sum);
                    sum.0
                },
                threads,
                warm,
                window,
            ))
        },
    },
    Contender {
        name: "simd-json (BorrowedValue)",
        version: "0.19.0",
        produces: "tree borrowing a mutable copy (`unsafe`, SIMD)",
        accepts: |s| {
            let mut bytes = s.as_bytes().to_vec();
            simd_json::to_borrowed_value(&mut bytes).is_ok()
        },
        load: |s| {
            let mut bytes = s.as_bytes().to_vec();
            let v = simd_json::to_borrowed_value(&mut bytes).ok()?;
            let mut sum = Sum::default();
            walk_simd_borrowed(&v, &mut sum);
            Some(sum.0)
        },
        hold: |s| {
            let mut bytes = s.as_bytes().to_vec();
            held(simd_json::to_borrowed_value(&mut bytes).ok())
        },
        shared: |s, threads, warm, window| {
            let bytes: &'static mut [u8] = Box::leak(s.as_bytes().to_vec().into_boxed_slice());
            let v = simd_json::to_borrowed_value(bytes).map_err(|e| e.to_string())?;
            Ok(reads(
                &v,
                |v| {
                    let mut sum = Sum::default();
                    walk_simd_borrowed(v, &mut sum);
                    sum.0
                },
                threads,
                warm,
                window,
            ))
        },
    },
    Contender {
        name: "sonic-rs (Value)",
        version: "0.5.12",
        produces: "owned tree (`unsafe`, SIMD)",
        accepts: |s| sonic_rs::from_str::<sonic_rs::Value>(s).is_ok(),
        load: |s| {
            let v: sonic_rs::Value = sonic_rs::from_str(s).ok()?;
            let mut sum = Sum::default();
            walk_sonic(&v, &mut sum);
            Some(sum.0)
        },
        hold: |s| held(sonic_rs::from_str::<sonic_rs::Value>(s).ok()),
        shared: |s, threads, warm, window| {
            let v: sonic_rs::Value = sonic_rs::from_str(s).map_err(|e| e.to_string())?;
            Ok(reads(
                &v,
                |v| {
                    let mut sum = Sum::default();
                    walk_sonic(v, &mut sum);
                    sum.0
                },
                threads,
                warm,
                window,
            ))
        },
    },
    Contender {
        name: "jiter (JsonValue)",
        version: "0.19.0",
        produces: "tree, strings borrowed where possible",
        accepts: |s| jiter::JsonValue::parse(s.as_bytes(), false).is_ok(),
        load: |s| {
            let v = jiter::JsonValue::parse(s.as_bytes(), false).ok()?;
            let mut sum = Sum::default();
            walk_jiter(&v, &mut sum);
            Some(sum.0)
        },
        hold: |s| held(jiter::JsonValue::parse(s.as_bytes(), false).ok()),
        shared: |s, threads, warm, window| {
            let v = jiter::JsonValue::parse(s.as_bytes(), false).map_err(|e| e.to_string())?;
            Ok(reads(
                &v,
                |v| {
                    let mut sum = Sum::default();
                    walk_jiter(v, &mut sum);
                    sum.0
                },
                threads,
                warm,
                window,
            ))
        },
    },
    Contender {
        name: "json (JsonValue)",
        version: "0.12.4",
        produces: "owned tree",
        accepts: |s| json::parse(s).is_ok(),
        load: |s| {
            let v = json::parse(s).ok()?;
            let mut sum = Sum::default();
            walk_json(&v, &mut sum);
            Some(sum.0)
        },
        hold: |s| held(json::parse(s).ok()),
        shared: |s, threads, warm, window| {
            let v = json::parse(s).map_err(|e| e.to_string())?;
            Ok(reads(
                &v,
                |v| {
                    let mut sum = Sum::default();
                    walk_json(v, &mut sum);
                    sum.0
                },
                threads,
                warm,
                window,
            ))
        },
    },
];

// ---------------------------------------------------------------------------
// Values as items, to compare crates
// ---------------------------------------------------------------------------

use forgo_lib_json::Item;

fn item_serde_json(v: &serde_json::Value) -> Item {
    use serde_json::Value as V;
    match v {
        V::Null => Item::Null,
        V::Bool(b) => Item::Bool(*b),
        V::Number(n) => n
            .as_u64()
            .map(Item::from)
            .or_else(|| n.as_i64().map(Item::from))
            .unwrap_or_else(|| Item::from(n.as_f64().unwrap_or(f64::NAN))),
        V::String(s) => Item::from(s.as_str()),
        V::Array(a) => a.iter().map(item_serde_json).collect(),
        V::Object(o) => Item::object(o.iter().map(|(k, v)| (k.as_str(), item_serde_json(v)))),
    }
}

fn item_simd_static(n: &simd_json::StaticNode) -> Item {
    use simd_json::StaticNode as N;
    match n {
        N::Null => Item::Null,
        N::Bool(b) => Item::Bool(*b),
        N::I64(i) => Item::from(*i),
        N::U64(u) => Item::from(*u),
        N::F64(f) => Item::from(*f),
    }
}

fn item_simd(v: &simd_json::OwnedValue) -> Item {
    use simd_json::OwnedValue as V;
    match v {
        V::Static(n) => item_simd_static(n),
        V::String(s) => Item::from(s.as_str()),
        V::Array(a) => a.iter().map(item_simd).collect(),
        V::Object(o) => Item::object(o.iter().map(|(k, v)| (k.as_str(), item_simd(v)))),
    }
}

fn item_simd_borrowed(v: &simd_json::BorrowedValue<'_>) -> Item {
    use simd_json::BorrowedValue as V;
    match v {
        V::Static(n) => item_simd_static(n),
        V::String(s) => Item::from(s.as_ref()),
        V::Array(a) => a.iter().map(item_simd_borrowed).collect(),
        V::Object(o) => Item::object(o.iter().map(|(k, v)| (k.as_ref(), item_simd_borrowed(v)))),
    }
}

fn item_sonic(v: &sonic_rs::Value) -> Item {
    use sonic_rs::{JsonContainerTrait, JsonType, JsonValueTrait};
    match v.get_type() {
        JsonType::Null => Item::Null,
        JsonType::Boolean => Item::Bool(v.as_bool().unwrap_or(false)),
        JsonType::Number => v
            .as_u64()
            .map(Item::from)
            .or_else(|| v.as_i64().map(Item::from))
            .unwrap_or_else(|| Item::from(v.as_f64().unwrap_or(f64::NAN))),
        JsonType::String => Item::from(v.as_str().unwrap_or("")),
        JsonType::Array => v
            .as_array()
            .map_or(Item::Null, |a| a.iter().map(item_sonic).collect()),
        JsonType::Object => v.as_object().map_or(Item::Null, |o| {
            Item::object(o.iter().map(|(k, v)| (k, item_sonic(v))))
        }),
    }
}

fn item_jiter(v: &jiter::JsonValue<'_>) -> Item {
    use jiter::JsonValue as V;
    match v {
        V::Null => Item::Null,
        V::Bool(b) => Item::Bool(*b),
        V::Int(i) => Item::from(*i),
        V::BigInt(b) => {
            forgo_lib_json::NumberBuf::parse(&b.to_string()).map_or(Item::Null, Item::Number)
        }
        V::Float(f) => Item::from(*f),
        V::Str(s) => Item::from(s.as_ref()),
        V::Array(a) => a.iter().map(item_jiter).collect(),
        V::Object(o) => Item::object(o.iter().map(|(k, v)| (k.as_ref(), item_jiter(v)))),
    }
}

fn item_json(v: &json::JsonValue) -> Item {
    use json::JsonValue as V;
    match v {
        V::Null => Item::Null,
        V::Boolean(b) => Item::Bool(*b),
        V::Number(n) => {
            let f: f64 = (*n).into();
            let i: Option<i64> = (*n).try_into().ok();
            match i.filter(|i| *i as f64 == f) {
                Some(i) => Item::from(i),
                None => Item::from(f),
            }
        }
        V::Short(s) => Item::from(s.as_str()),
        V::String(s) => Item::from(s.as_str()),
        V::Array(a) => a.iter().map(item_json).collect(),
        V::Object(o) => Item::object(o.iter().map(|(k, v)| (k, item_json(v)))),
    }
}

/// What `name` reads from `text`, as an item: `None` if it rejects it.
pub fn item(name: &str, text: &str) -> Option<Item> {
    match name {
        "forgo_lib_json" => forgo_lib_json::Document::parse(text)
            .ok()
            .map(|d| d.to_item()),
        "serde_json (Value)" => serde_json::from_str(text).ok().map(|v| item_serde_json(&v)),
        "simd-json (OwnedValue)" => simd_owned(text).map(|v| item_simd(&v)),
        "simd-json (BorrowedValue)" => {
            let mut bytes = text.as_bytes().to_vec();
            simd_json::to_borrowed_value(&mut bytes)
                .ok()
                .map(|v| item_simd_borrowed(&v))
        }
        "sonic-rs (Value)" => sonic_rs::from_str(text).ok().map(|v| item_sonic(&v)),
        "jiter (JsonValue)" => jiter::JsonValue::parse(text.as_bytes(), false)
            .ok()
            .map(|v| item_jiter(&v)),
        "json (JsonValue)" => json::parse(text).ok().map(|v| item_json(&v)),
        _ => None,
    }
}
