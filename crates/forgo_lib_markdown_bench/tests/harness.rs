//! The benchmark itself works: every contender handles every input it is
//! measured on, and every section measures each crate without an error.

use forgo_lib_markdown_bench::{CONTENDERS, GFM_INPUTS, INPUTS, input_text};

#[test]
fn every_contender_handles_every_input() {
    for (name, _) in INPUTS {
        let Ok(text) = input_text(name) else {
            // The real files are fetched by scripts/fetch-inputs.sh.
            continue;
        };
        for c in CONTENDERS {
            let html = (c.html)(&text);
            assert!(html.len() > text.len() / 2, "{}: {name}", c.name);
            assert!((c.walk)(&text) != 0, "{}: {name}", c.name);
            (c.hold)(&text);
            if GFM_INPUTS.contains(name) {
                assert!((c.gfm)(&text).len() > text.len() / 2, "{}: {name}", c.name);
            }
        }
    }
}

#[test]
fn generated_inputs_are_what_they_say() {
    let mixed = input_text("mixed 2 MB").unwrap();
    assert!(mixed.len() >= 2 * 1024 * 1024 && mixed.len() < 2 * 1024 * 1024 + 2048);
    let readme = input_text("README 1 KB").unwrap();
    assert!((900..1300).contains(&readme.len()), "{}", readme.len());
    let doc =
        forgo_lib_markdown::Document::parse_with(&mixed, &forgo_lib_markdown::ParseOptions::gfm());
    let html = doc.to_html();
    for tag in [
        "<table>",
        "<del>",
        "<input type=\"checkbox\"",
        "<blockquote>",
        "<pre><code class=\"language-rust\">",
        "<a href=\"http://www.example.net/",
    ] {
        assert!(html.contains(tag), "{tag}");
    }
}

/// Runs the `measure` binary for one section, crate and input, quickly.
fn measure(exe: &str, args: &[&str]) -> String {
    let mut all: Vec<&str> = args.to_vec();
    all.push("--quick");
    let out = std::process::Command::new(exe).args(&all).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn every_section_measures() {
    let timed = env!("CARGO_BIN_EXE_measure");
    let counted = env!("CARGO_BIN_EXE_measure-mem");
    for c in CONTENDERS {
        for (exe, section, extra) in [
            (timed, "html", None),
            (timed, "gfm", None),
            (timed, "walk", None),
            (timed, "latency", None),
            (counted, "memory", None),
            (timed, "threads", Some("2")),
        ] {
            let mut args = vec![section, c.name, "README 1 KB"];
            args.extend(extra);
            let reply = measure(exe, &args);
            assert!(reply.starts_with("ok"), "{section} {}: {reply}", c.name);
        }
    }
    let reply = measure(timed, &["memory", "comrak", "README 1 KB"]);
    assert!(reply.contains("measure-mem"), "{reply}");
}
