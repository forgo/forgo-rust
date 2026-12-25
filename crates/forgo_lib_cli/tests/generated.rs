//! What the spec generates: help, man pages and the manifest.

mod common;

use common::spec;
use forgo_lib_cli::manifest::{Manifest, PROTOCOL};
use forgo_lib_cli::{help, man};

#[test]
fn help_for_the_top_and_a_subcommand() {
    assert_eq!(
        help::help(&spec(), &[], "forgo-demo", 80),
        "Hides files in pictures

Hides a file in a PNG's pixels, encrypted.

The key is read from standard input.

Usage: forgo-demo [OPTIONS] <COMMAND>

Commands:
  hide    Hide a file in a picture
  reveal  Get a file back out

Options:
  -v, --verbose       Say more
      --color <WHEN>  [default: auto] [one of: auto, always, never]
  -h, --help          Show this help
  -V, --version       Show the version
"
    );
    assert_eq!(
        help::help(&spec(), &["hide".into()], "forgo demo", 60),
        "Hide a file in a picture

Usage: forgo demo hide [OPTIONS] <FILE> <COVER>

Arguments:
  <FILE>   The file to hide
  <COVER>  The picture to hide it in

Options:
  -v, --verbose        Say more
      --color <WHEN>   [default: auto]
                       [one of: auto, always, never]
  -o, --out <PNG>      Where to write the picture
  -r, --rate <RATE>    Bits per pixel [config: rate]
                       [default: 0.15]
      --level <LEVEL>  [config: level] [one of: fast, best]
  -f, --force          Overwrite the output
                       [env: DEMO_FORCE]
  -h, --help           Show this help

Examples:
  forgo demo hide notes.txt cat.png -o out.png
      Hide notes.txt in cat.png
"
    );
}

#[test]
fn man_pages_for_every_visible_command() {
    let pages = man::pages(&spec(), "1.2.3");
    let names: Vec<&str> = pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        ["forgo-demo.1", "forgo-demo-hide.1", "forgo-demo-reveal.1"]
    );
    let top = &pages[0].text;
    assert!(top.starts_with(".TH FORGO\\-DEMO 1 \"\" \"forgo\\-demo 1.2.3\" \"User Commands\"\n.SH NAME\nforgo\\-demo \\- Hides files in pictures\n"));
    assert!(top.contains(".SH DESCRIPTION\nHides a file in a PNG's pixels, encrypted.\n.PP\nThe key is read from standard input.\n"));
    assert!(top.contains(
        ".TP\n\\fBhide\\fR\nHide a file in a picture See \\fBforgo\\-demo\\-hide\\fR(1)."
    ));
    let hide = &pages[1].text;
    assert!(hide.contains(
        ".TP\n\\fBforgo\\-demo hide notes.txt cat.png \\-o out.png\\fR\nHide notes.txt in cat.png\n"
    ));
    assert!(hide.contains(".SH ENVIRONMENT\n.TP\n\\fBDEMO_FORCE\\fR\n"));
    assert!(hide.ends_with(".SH SEE ALSO\n\\fBforgo\\-demo\\fR(1)\n"));
    // A line starting with a dot isn't read as a request.
    let odd = &man::pages(
        &forgo_lib_cli::Command::new("x").long_about(".hidden \\ text"),
        "1",
    )[0]
    .text;
    assert!(odd.contains("\\&.hidden \\e text"), "{odd}");
}

/// The pages are valid roff, by whichever checker the machine has.
#[test]
fn man_pages_pass_a_roff_checker() {
    let dir = std::env::temp_dir().join(format!("forgo-cli-man-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let have = |tool: &str| {
        std::process::Command::new(tool)
            .arg("--version")
            .output()
            .is_ok()
    };
    let checker: Option<(&str, &[&str])> = if have("mandoc") {
        Some(("mandoc", &["-T", "lint", "-W", "warning"]))
    } else if have("groff") {
        Some(("groff", &["-man", "-ww", "-z"]))
    } else {
        None
    };
    let Some((tool, flags)) = checker else {
        eprintln!("no mandoc or groff: skipped");
        return;
    };
    for p in man::pages(&spec(), "1.2.3") {
        let path = dir.join(&p.name);
        std::fs::write(&path, &p.text).unwrap();
        let out = std::process::Command::new(tool)
            .args(flags)
            .arg(&path)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        // mandoc's lint level also notes a missing date and section
        // order; only warnings and worse matter.
        let bad: Vec<&str> = said
            .lines()
            .filter(|l| {
                l.contains("WARNING") || l.contains("ERROR") || (tool == "groff" && !l.is_empty())
            })
            .filter(|l| !l.contains("missing date") && !l.contains("date missing"))
            .collect();
        assert!(bad.is_empty(), "{}: {}", p.name, bad.join("\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_manifest_round_trips() {
    let m = Manifest::of(&spec(), "1.2.3", Some("^0.1"));
    assert_eq!(m.name, "demo");
    assert_eq!(m.protocol, PROTOCOL);
    assert_eq!(m.commands.len(), 3);
    let text = m.to_toml();
    assert!(
        text.starts_with(
            "name = \"demo\"\nversion = \"1.2.3\"\nprotocol = 1\nrequires-forgo = \"^0.1\"\n"
        ),
        "{text}"
    );
    assert_eq!(Manifest::parse(&text).unwrap(), m);
    let none = Manifest::of(&spec(), "1.2.3", None);
    assert_eq!(Manifest::parse(&none.to_toml()).unwrap(), none);
    assert_eq!(
        Manifest::parse("name = \"x\"").unwrap_err(),
        "the manifest has no 'protocol'"
    );
}
