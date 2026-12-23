//! Sites made from a small workspace, and every document of this repository
//! checked.

use forgo_docs::{Problem, Workspace, build, sites};
use std::fs;
use std::path::{Path, PathBuf};

/// A workspace of `files` in a new directory.
fn workspace(name: &str, files: &[(&str, &str)]) -> (PathBuf, Workspace) {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&root);
    let manifest = "[package]\nname = \"x\"\ndescription = \"Reads <a>.\"\n";
    let mut all = vec![
        ("README.md", "# Root\n\n[a](crates/forgo_lib_a)\n"),
        ("crates/forgo_lib_a/Cargo.toml", manifest),
        ("crates/forgo_lib_b_wasm/Cargo.toml", manifest),
        ("crates/forgo_lib_b_wasm/README.md", "# B\n"),
    ];
    all.extend(files);
    for (file, text) in all {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let workspace = Workspace::open(&root).unwrap();
    (root, workspace)
}

fn html(workspace: &Workspace, page: &str) -> (String, Vec<Problem>) {
    let (files, problems) = build(workspace, &[]).unwrap();
    let found = files.into_iter().find(|(p, _)| p == Path::new(page));
    (found.unwrap_or_else(|| panic!("no {page}")).1, problems)
}

#[track_caller]
fn has(html: &str, part: &str) {
    assert!(html.contains(part), "no {part:?} in {html}");
}

#[test]
fn links_lead_to_pages_files_and_headings() {
    let (_, w) = workspace(
        "links",
        &[
            (
                "crates/forgo_lib_a/README.md",
                "# A\n\n## Use it\n\n[1](COMPLIANCE.md#the-rules) [2](../forgo_lib_b_wasm) \
                 [3](../../README.md) [4](src/lib.rs) [5](src) [6](#use-it) [7](https://x.test) \
                 [8](../forgo_lib_a_bench) [9](docs/10-editing.md)\n",
            ),
            ("crates/forgo_lib_a/COMPLIANCE.md", "# C\n\n## The rules\n"),
            ("crates/forgo_lib_a/src/lib.rs", ""),
            ("crates/forgo_lib_a/docs/10-editing.md", "# Edit & keep\n"),
            ("crates/forgo_lib_a_bench/README.md", "# How\n"),
        ],
    );
    let (page, problems) = html(&w, "a/index.html");
    assert_eq!(problems, []);
    let github = "https://github.com/forgo/forgo-rust";
    for (n, href) in [
        (1, "compliance.html#the-rules"),
        (2, "../b-wasm/index.html"),
        (3, "../index.html"),
        (
            4,
            &format!("{github}/blob/main/crates/forgo_lib_a/src/lib.rs"),
        ),
        (5, &format!("{github}/tree/main/crates/forgo_lib_a/src")),
        (6, "#use-it"),
        (7, "https://x.test"),
        (8, "measuring.html"),
        (9, "editing.html"),
    ] {
        has(&page, &format!("<a href=\"{href}\">{n}</a>"));
    }
    // The guide is in the navigation, by its title; the description and
    // titles are escaped.
    has(
        &page,
        "<li><a href=\"editing.html\">Edit &amp; keep</a></li>",
    );
    has(&page, "<title>forgo/a: Reads &lt;a&gt;.</title>");
    // The bench crate has no site of its own, and the root links down.
    assert_eq!(w.sites.len(), 3);
    let (root, _) = html(&w, "index.html");
    has(&root, "<a href=\"a/index.html\">a</a>");
}

#[test]
fn links_that_lead_nowhere_are_problems() {
    let (_, w) = workspace(
        "nowhere",
        &[(
            "crates/forgo_lib_a/README.md",
            "# A\n\n[1](GONE.md)\n[2](#gone)\n\n[3](../forgo_lib_b_wasm#gone)\n\n[4](../../../x)\n",
        )],
    );
    let (_, problems) = html(&w, "a/index.html");
    let file = "crates/forgo_lib_a/README.md";
    assert_eq!(
        problems.iter().map(Problem::to_string).collect::<Vec<_>>(),
        [
            format!("{file}:3: link to GONE.md: no crates/forgo_lib_a/GONE.md"),
            format!("{file}:4: link to #gone: no such heading in {file}"),
            format!(
                "{file}:6: link to #gone: no such heading in crates/forgo_lib_b_wasm/README.md"
            ),
            format!("{file}:8: link to ../../../x: outside the repository"),
        ]
    );
}

#[test]
fn code_headings_and_tables() {
    let (_, w) = workspace(
        "code",
        &[(
            "crates/forgo_lib_a/README.md",
            "# A\n\n## One `x`\n\n```rust,no_run\n# use a;\nfn f() {}\n```\n\n## Two\n\n\
             ```unknown\n<b>\n```\n\n| a |\n|---|\n| b |\n",
        )],
    );
    let (page, problems) = html(&w, "a/index.html");
    assert_eq!(problems, []);
    has(&page, "<span class=\"hl-keyword.other.fn.rust\">fn</span>");
    assert!(!page.contains("use a"), "a hidden line is shown");
    has(&page, "<pre class=\"hl\"><code>&lt;b&gt;\n</code></pre>");
    has(
        &page,
        "<h2 id=\"one-x\">One <code>x</code> <a class=\"anchor\" href=\"#one-x\"",
    );
    has(
        &page,
        "<li class=\"level-2\"><a href=\"#one-x\">One x</a></li>",
    );
    has(&page, "tabindex=\"0\"><table>");
}

#[test]
fn one_librarys_site_alone() {
    let (_, w) = workspace("alone", &[("crates/forgo_lib_a/README.md", "# A\n")]);
    let (files, _) = build(&w, &["forgo_lib_a".into()]).unwrap();
    assert!(files.iter().all(|(p, _)| p.starts_with("a")));
    assert!(build(&w, &["forgo_lib_c".into()]).is_err());
}

/// Every link in this repository's documents leads somewhere.
#[test]
fn this_repositorys_documents_have_no_problems() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let w = Workspace::open(root).unwrap();
    let (files, problems) = build(&w, &[]).unwrap();
    let problems: Vec<_> = problems.iter().map(Problem::to_string).collect();
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    assert!(files.len() > 60, "only {} files", files.len());
}

#[test]
fn each_site_has_its_search_index() {
    let (_, w) = workspace(
        "search",
        &[(
            "crates/forgo_lib_a/README.md",
            "# A\n\nsome \"text\"\n\n## Use\n\n```rust\n# hidden\nshown();\n```\n",
        )],
    );
    let (index, _) = html(&w, "a/search.js");
    assert_eq!(
        index,
        "window.searchIndex = [\n\
         [\"index.html#a\",\"Overview\",\"A\",\"some \\\"text\\\"\"],\n\
         [\"index.html#use\",\"Overview\",\"Use\",\"shown();\"]\n];\n"
    );
}

#[test]
fn the_api_reference_is_linked_when_it_is_made() {
    let files = [
        ("crates/forgo_lib_a/README.md", "# A\n"),
        ("crates/forgo_lib_b_wasm/COMPLIANCE.md", "# C\n"),
    ];
    let (_, mut w) = workspace("api", &files);
    let link = "<a href=\"api/forgo_lib_a/index.html\">API reference</a>";
    assert!(!html(&w, "a/index.html").0.contains(link));
    w.api = true;
    has(&html(&w, "a/index.html").0, link);
    // A wasm crate's API isn't Rust's.
    assert!(!html(&w, "b-wasm/index.html").0.contains("API reference"));
}

#[test]
fn only_the_sites_named_are_deployed() {
    let list = |names: &str| format!("domain = \"x.test\"\nnames = [{names}]\n");
    let made = |dir: &str, names: &str| {
        let (_, w) = workspace(
            dir,
            &[
                ("crates/forgo_lib_a/README.md", "# A\n"),
                (sites::LIST, &list(names)),
            ],
        );
        sites::build(&w)
    };
    let files = made("deployed", "\"a\"").unwrap();
    let names: Vec<_> = files.iter().map(|(p, _)| p.to_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "a/wrangler.json",
            "a/public/index.html",
            "a/public/404.html",
            "a/public/site.css",
            "a/public/_headers"
        ]
    );
    has(&files[0].1, "\"pattern\": \"a.x.test\"");
    has(&files[0].1, "\"workers_dev\": false");
    has(&files[1].1, "<h1>forgo_lib_a</h1>");
    assert_eq!(sites::unsafe_to_publish(&files, &[]), []);
    assert!(made("unknown", "\"nope\"").unwrap_err().contains("nope"));
    assert!(made("twice", "\"a\", \"a\"").unwrap_err().contains("twice"));
}

#[test]
fn what_must_not_be_public_is_found() {
    let personal = ["Jo Doe".to_string()];
    for (text, bad) in [
        ("write to jo.doe+x@mail.example.com.", true),
        ("see /Users/jo/code", true),
        ("see /home/jo", true),
        ("https://x.some-one.workers.dev", true),
        ("by jo doe", true),
        ("-----BEGIN PRIVATE KEY-----", true),
        ("token ghp_abc", true),
        ("@media (width > 1px) { a@b }", false),
        ("npm i @types/node, actions/checkout@v7.0.1", false),
        ("the /Users/ directory", false),
    ] {
        let files = vec![(PathBuf::from("a/public/index.html"), text.to_string())];
        let found = sites::unsafe_to_publish(&files, &personal);
        assert_eq!(!found.is_empty(), bad, "{text}");
        // Never said back: CI's logs are public.
        assert!(!found.iter().any(|p| p.message.contains("jo")), "{text}");
    }
    let files = vec![(PathBuf::from("a/public/.env"), String::new())];
    assert_eq!(sites::unsafe_to_publish(&files, &[]).len(), 1);
}

/// This repository's own list.
#[test]
fn what_is_deployed_is_safe() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = sites::build(&Workspace::open(&root).unwrap()).unwrap();
    assert_eq!(sites::unsafe_to_publish(&files, &[]), []);
}
