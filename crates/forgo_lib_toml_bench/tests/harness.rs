//! The measurement harness's own rules (forgo_bench_harness has no
//! lockfile of its own, so its tests run here).

use forgo_bench_harness::child::median;
use forgo_bench_harness::format::{bytes, int, sig};
use forgo_bench_harness::runs::Run;
use forgo_bench_harness::sample::{IsSync, NotSync, thread_counts};
use forgo_bench_harness::score::{self, Better, Reason, Scored, Verdict, every};

fn run(values: &[(&str, f64)]) -> Run {
    let mut r = Run::new("test", false);
    for (krate, v) in values {
        r.add("speed", krate, "input", vec![vec![*v], vec![*v]]);
    }
    r
}

const FASTER: &[Scored] = &[Scored {
    section: "speed",
    index: 0,
    metric: "MB/s",
    better: Better::Higher,
    forgo: "forgo",
    format: sig,
    pick: every,
}];

const SMALLER: &[Scored] = &[Scored {
    section: "speed",
    index: 0,
    metric: "bytes",
    better: Better::Lower,
    forgo: "forgo",
    format: sig,
    pick: every,
}];

fn verdict(scored: &[Scored], runs: &[Run]) -> (Verdict, f64) {
    let rows = score::rows(runs, scored, &[], "forgo");
    assert_eq!(rows.len(), 1);
    (rows[0].verdict, rows[0].margin)
}

#[test]
fn a_win_must_hold_in_every_run() {
    let runs = [
        run(&[("forgo", 110.0), ("other", 100.0)]),
        run(&[("forgo", 104.0), ("other", 100.0)]),
        run(&[("forgo", 120.0), ("other", 100.0)]),
    ];
    assert_eq!(verdict(FASTER, &runs).0, Verdict::Win);
    // One run within 3% makes it a tie.
    let runs = [
        run(&[("forgo", 110.0), ("other", 100.0)]),
        run(&[("forgo", 102.0), ("other", 100.0)]),
        run(&[("forgo", 120.0), ("other", 100.0)]),
    ];
    assert_eq!(verdict(FASTER, &runs).0, Verdict::Tie);
}

#[test]
fn a_loss_is_judged_on_the_median_run() {
    let runs = [
        run(&[("forgo", 90.0), ("other", 100.0)]),
        run(&[("forgo", 101.0), ("other", 100.0)]),
        run(&[("forgo", 80.0), ("other", 100.0)]),
    ];
    let (v, margin) = verdict(FASTER, &runs);
    assert_eq!(v, Verdict::Loss);
    assert!((margin + 0.10).abs() < 1e-9, "{margin}");
}

#[test]
fn lower_is_better_where_asked() {
    let runs = [run(&[("forgo", 50.0), ("other", 100.0)])];
    let (v, margin) = verdict(SMALLER, &runs);
    assert_eq!(v, Verdict::Win);
    assert!((margin - 1.0).abs() < 1e-9, "{margin}");
}

#[test]
fn the_best_other_crate_is_the_comparison_and_forgo_variants_are_not() {
    let runs = [run(&[
        ("forgo", 100.0),
        ("forgo (again)", 300.0),
        ("slow", 50.0),
        ("fast", 99.0),
    ])];
    let rows = score::rows(&runs, FASTER, &[], "forgo");
    assert_eq!(rows[0].best.as_ref().map(|(c, _)| c.as_str()), Some("fast"));
    assert_eq!(rows[0].verdict, Verdict::Tie);
}

#[test]
fn without_another_crate_it_is_only_forgo() {
    let runs = [run(&[("forgo", 100.0)])];
    assert_eq!(verdict(FASTER, &runs).0, Verdict::Only);
}

#[test]
fn ties_and_losses_need_reasons_to_publish() {
    let runs = [run(&[("forgo", 80.0), ("other", 100.0)])];
    let rows = score::rows(&runs, FASTER, &[], "forgo");
    let problems = score::problems(&runs, &rows, None);
    assert!(
        problems.iter().any(|p| p.contains("no reason")),
        "{problems:?}"
    );
    assert!(
        problems.iter().any(|p| p.contains("publishing needs 3")),
        "{problems:?}"
    );
    let reasons = [Reason {
        metric: "MB/s",
        input: "",
        why: "because",
    }];
    let rows = score::rows(&runs, FASTER, &reasons, "forgo");
    assert_eq!(rows[0].why, Some("because"));
    let problems = score::problems(&runs, &rows, None);
    assert!(
        !problems.iter().any(|p| p.contains("no reason")),
        "{problems:?}"
    );
}

#[test]
fn the_self_check_catches_a_noisy_run() {
    let r = run(&[("forgo", 100.0), ("forgo (again)", 90.0), ("other", 50.0)]);
    let rows = score::rows(std::slice::from_ref(&r), FASTER, &[], "forgo");
    let problems = score::problems(&[r], &rows, Some(("speed", "forgo", "forgo (again)")));
    assert!(
        problems.iter().any(|p| p.contains("against itself")),
        "{problems:?}"
    );
}

#[test]
fn runs_save_and_load() {
    let mut r = run(&[("forgo", 1.5), ("other", 2.5)]);
    let dir = std::env::temp_dir().join(format!("forgo-harness-test-{}", std::process::id()));
    let path = r.save(&dir).expect("saved");
    let back = Run::load(&path).expect("loaded");
    assert_eq!(back.value("speed", "other", "input", 0), Some(2.5));
    assert_eq!(back.crates("speed"), ["forgo", "other"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn medians() {
    assert_eq!(median([3.0, 1.0, 2.0]), 2.0);
    assert_eq!(median([4.0, 1.0, 2.0, 3.0]), 2.5);
    assert!(median([]).is_nan());
    assert_eq!(median([f64::NAN, 1.0]), 1.0);
}

#[test]
fn formats() {
    assert_eq!(int(1234567.0), "1,234,567");
    assert_eq!(int(999.0), "999");
    assert_eq!(sig(1234.4), "1,234");
    assert_eq!(sig(12.34), "12.3");
    assert_eq!(sig(1.234), "1.23");
    assert_eq!(sig(0.1234), "0.123");
    assert_eq!(bytes(1_830_000.0), "1.83 MB");
    assert_eq!(bytes(2_800.0), "2.8 KB");
    assert_eq!(bytes(12.0), "12 B");
}

#[test]
fn sync_is_decided_by_the_compiler() {
    const { assert!(IsSync::<u8>::SYNC) };
    const { assert!(IsSync::<std::sync::Arc<str>>::SYNC) };
    const { assert!(!IsSync::<std::cell::Cell<u8>>::SYNC) };
    const { assert!(!IsSync::<std::rc::Rc<u8>>::SYNC) };
}

#[test]
fn thread_counts_cover_the_core_kinds_once() {
    assert_eq!(thread_counts(8, 12), [1, 2, 4, 8, 12]);
    assert_eq!(thread_counts(4, 4), [1, 2, 4]);
    assert_eq!(thread_counts(2, 2), [1, 2]);
    assert_eq!(thread_counts(6, 8), [1, 2, 4, 6, 8]);
}
