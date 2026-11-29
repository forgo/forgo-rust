//! "Edit, then write": every editor makes the five edits and writes
//! everything else back byte for byte, and `check` catches outputs that
//! don't.

use std::sync::LazyLock;

use forgo_lib_yaml_bench::inputs::{small_document, synthetic_inputs};
use forgo_lib_yaml_bench::libs::edits::{self, EDITORS};

/// The "k8s" input: 800 Deployments.
static K8S: LazyLock<String> = LazyLock::new(|| {
    synthetic_inputs()
        .into_iter()
        .find(|i| i.name == "k8s")
        .expect("a k8s input")
        .text
});

/// `text` with the five edits made by hand to Deployment `i`, in the
/// natural formatting.
fn natural(text: &str, i: usize) -> String {
    let start = text
        .find(&format!("---\n# Deployment {i}\n"))
        .expect("the Deployment");
    let end = text[start + 4..]
        .find("---\n")
        .map_or(text.len(), |e| start + 4 + e);
    let mut doc = text[start..end].to_string();
    let annotations = format!("  annotations:\n    deployment.kubernetes.io/revision: \"{i}\"\n");
    for (from, to) in [
        ("team: \"platform\"}", "team: \"platform\", env: prod}"),
        (annotations.as_str(), ""),
        ("  replicas: 3\n", "  replicas: 5\n"),
        (
            "\"30s\"}'\n",
            "\"30s\"}'\n            - name: MODE\n              value: fast\n",
        ),
        ("\"8080\"]\n", "\"8080\", \"--verbose\"]\n"),
    ] {
        assert!(doc.contains(from), "Deployment {i} has no {from:?}");
        doc = doc.replacen(from, to, 1);
    }
    format!("{}{doc}{}", &text[..start], &text[end..])
}

#[test]
fn doc_indexes() {
    assert_eq!(edits::doc_index("1 KB"), 0);
    assert_eq!(edits::doc_index("k8s"), 400);
}

#[test]
fn every_editor_makes_the_five_edits() {
    let inputs = [("1 KB", small_document().text), ("k8s", K8S.clone())];
    let mut failures = Vec::new();
    for (input, text) in &inputs {
        let doc = edits::doc_index(input);
        for editor in EDITORS {
            let result =
                edits::edit(editor, text, doc).and_then(|out| edits::check(text, &out, doc));
            if let Err(e) = result {
                failures.push(format!("{editor} on {input}: {e}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn edits_that_find_nothing_fail() {
    for editor in EDITORS {
        let err = edits::edit(editor, "---\nkind: Deployment\n", 0).unwrap_err();
        assert!(err.starts_with("can't "), "{editor}: {err}");
    }
}

#[test]
fn check_accepts_the_natural_edits() {
    let small = small_document().text;
    assert_eq!(edits::check(&small, &natural(&small, 0), 0), Ok(()));
    assert_eq!(edits::check(&K8S, &natural(&K8S, 400), 400), Ok(()));
}

#[test]
fn check_accepts_touched_lines_written_differently() {
    let input = small_document().text;
    let want = natural(&input, 0);
    for (from, to) in [
        ("\"--verbose\"]", "--verbose]"),
        ("env: prod}", "\"env\": 'prod'}"),
        (
            "- name: MODE\n              value: fast\n",
            "- {name: MODE, value: fast}\n",
        ),
        (
            "  labels: {app: service-0, tier: backend, team: \"platform\", env: prod}\n",
            "  labels:\n    app: service-0\n    tier: backend\n    team: platform\n    env: prod\n",
        ),
    ] {
        assert!(want.contains(from));
        let out = want.replacen(from, to, 1);
        assert_eq!(edits::check(&input, &out, 0), Ok(()), "{to:?}");
    }
}

#[test]
fn check_rejects_wrong_values_in_the_touched_lines() {
    let input = small_document().text;
    let want = natural(&input, 0);
    let env = "            - name: MODE\n              value: fast\n";
    for (from, to, at) in [
        ("replicas: 5", "replicas: \"5\"", "spec.replicas"),
        ("env: prod}", "env: dev}", "metadata.labels.env"),
        (
            ", \"--verbose\"]",
            "]",
            "spec.template.spec.containers[0].command",
        ),
        (env, "", "spec.template.spec.containers[0].env"),
        (
            "env: prod}",
            "env: prod}\n  annotations: {}",
            "metadata.annotations (extra)",
        ),
    ] {
        assert!(want.contains(from));
        let out = want.replacen(from, to, 1);
        let err = format!("wrong: the edited document differs at `{at}`");
        assert_eq!(edits::check(&input, &out, 0), Err(err), "{to:?}");
    }
}

#[test]
fn check_rejects_changes_to_other_documents() {
    let input = &*K8S;
    let want = natural(input, 400);
    let wrong = |n: usize| {
        let s = if n == 1 { "" } else { "s" };
        Err(format!("wrong: changes {n} byte{s} outside the edits"))
    };
    let check = |out: &str| edits::check(input, out, 400);

    // Next to the edited document: Deployment 401's replicas.
    let out = replace_in(&want, 401, "replicas: 3", "replicas: 4");
    assert_eq!(check(&out), wrong(1));

    // Far from it: Deployment 0's comment, the last line break.
    assert_eq!(
        check(&replace_in(&want, 0, "# Deployment 0\n", "")),
        wrong(15)
    );
    assert_eq!(check(want.strip_suffix('\n').unwrap()), wrong(1));

    // Two documents run together.
    let out = replace_in(&want, 6, "---\n# Deployment 7\n", "# Deployment 7\n");
    assert_eq!(check(&out), wrong(4));

    // The edited document's other lines: a blank line added, and a
    // rewritten line beside a touched one (which counts whole).
    let out = replace_in(&want, 400, "  selector:\n", "  selector:\n\n");
    assert_eq!(check(&out), wrong(1));
    let out = replace_in(&want, 400, "namespace: production\n", "namespace: prod\n");
    assert_eq!(check(&out), wrong(24));

    // The edits made to the next document instead: its labels and
    // annotations lines (61 bytes differ), replicas (1), env item (51)
    // and command (13).
    assert_eq!(check(&natural(input, 401)), wrong(126));

    // Every document requoted: 10 bytes in each of the other 799.
    let out = want.replace("team: \"platform\"", "team: platform");
    assert_eq!(check(&out), wrong(7990));
    // Every `---` gone: the stream compared as a whole.
    assert_eq!(check(&want.replace("---\n", "")), wrong(3200));
    // Everything reindented: too much to align, so all of it counts.
    let out: String = want.lines().map(|l| format!("  {l}\n")).collect();
    let err = check(&out).unwrap_err();
    let n: usize = err
        .strip_prefix("wrong: changes ")
        .and_then(|e| e.strip_suffix(" bytes outside the edits"))
        .and_then(|n| n.parse().ok())
        .expect(&err);
    assert!(n > want.len(), "{err}");
}

/// `text` with the first `from` after Deployment `i`'s comment replaced.
fn replace_in(text: &str, i: usize, from: &str, to: &str) -> String {
    let at = text.find(&format!("# Deployment {i}\n")).unwrap();
    let at = at + text[at..].find(from).expect("the text to replace");
    format!("{}{to}{}", &text[..at], &text[at + from.len()..])
}
