//! The benchmark itself works: every contender accepts every input it is
//! measured on, and every section measures each crate without an error
//! (or with the error the report expects).

use forgo_lib_json_bench::{CONTENDERS, INPUTS, input_text};

#[test]
fn every_contender_accepts_every_input() {
    for (name, _) in INPUTS {
        let Ok(text) = input_text(name) else {
            // The real files are fetched by scripts/fetch-inputs.sh.
            continue;
        };
        for c in CONTENDERS {
            assert!((c.accepts)(&text), "{} rejects {name}", c.name);
            assert!((c.load)(&text).is_some(), "{} can't read {name}", c.name);
            assert!((c.hold)(&text), "{} can't hold {name}", c.name);
        }
    }
}

#[test]
fn generated_inputs_are_what_they_say() {
    let records = input_text("records 5 MB").unwrap();
    assert!(records.len() >= 5 * 1024 * 1024 && records.len() < 5 * 1024 * 1024 + 1024);
    assert!(forgo_lib_json::Document::parse(&records).is_ok());
    let pretty = input_text("pretty 2 MB").unwrap();
    assert!(pretty.lines().count() > 50_000);
    let settings = input_text("settings 100 KB (JSONC)").unwrap();
    assert!(forgo_lib_json::Document::parse(&settings).is_err());
    assert!(forgo_lib_json::Document::parse_jsonc(&settings).is_ok());
    let log = input_text("log 20 MB (JSONL)").unwrap();
    assert!(forgo_lib_json::Lines::parse(&log).unwrap().len() > 100_000);
    let tsconfig = input_text("tsconfig.json").unwrap();
    assert!(forgo_lib_json::Document::parse_jsonc(&tsconfig).is_ok());
}

/// Runs the `measure` binary for one section, crate and input, quickly.
fn measure(args: &[&str]) -> String {
    let exe = env!("CARGO_BIN_EXE_measure");
    let mut all: Vec<&str> = args.to_vec();
    all.push("--quick");
    let out = std::process::Command::new(exe).args(&all).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn every_section_measures() {
    let ok = |args: &[&str]| {
        let reply = measure(args);
        assert!(reply.starts_with("ok "), "{args:?}: {reply}");
    };
    ok(&["speed", "forgo_lib_json", "package.json 1 KB"]);
    ok(&["speed", "forgo_lib_json (again)", "package.json 1 KB"]);
    ok(&["threads", "serde_json (Value)", "package.json 1 KB", "2"]);
    ok(&["shared", "sonic-rs (Value)", "package.json 1 KB", "2"]);
    for e in ["forgo_lib_json", "jsonc-parser (CST)"] {
        ok(&["edit", e, "package.json"]);
        ok(&["edit", e, "tsconfig.json"]);
    }
    for j in ["forgo_lib_json", "jsonc-parser"] {
        ok(&["jsonc", j, "tsconfig.json"]);
    }
    assert!(measure(&["speed", "no such crate", "package.json 1 KB"]).starts_with("err "));
}
