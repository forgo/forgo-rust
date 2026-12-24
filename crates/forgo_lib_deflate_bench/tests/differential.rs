//! Every crate reads every crate's streams, and judges damaged streams as
//! C zlib does (see `forgo_lib_deflate_bench::agree`). On generated inputs
//! always; on the Silesia files too when they've been fetched (and then
//! required, with `DEFLATE_BENCH_INPUTS_REQUIRED=1`).

use forgo_lib_deflate_bench::agree;

#[test]
fn every_crate_reads_every_stream() {
    if std::env::var("DEFLATE_BENCH_INPUTS_REQUIRED").as_deref() == Ok("1") {
        assert!(
            forgo_lib_deflate_bench::have_silesia(),
            "the Silesia files are missing: run scripts/fetch-inputs.sh"
        );
    }
    let (count, failed) = agree::cross(&agree::inputs());
    for f in &failed {
        eprintln!(
            "{}: {} can't read {}'s level {} ({})",
            f.input, f.consumer, f.producer, f.level, f.error
        );
    }
    assert!(count > 100, "only {count} readings");
    assert!(
        failed.is_empty(),
        "{} of {count} streams unread",
        failed.len()
    );
}

/// Crates whose verdict on damaged streams may differ from C zlib's, and
/// why; any other disagreement fails the test. None so far: every crate
/// judges all 6,000 damaged streams as C zlib does.
const KNOWN: &[(&str, &str)] = &[];

#[test]
fn damaged_streams_judged_as_zlib_judges_them() {
    let (cases, counts) = agree::damaged();
    assert_eq!(cases, 3 * agree::DAMAGED_PER_LEVEL);
    for (name, n) in counts {
        println!("{name}: {n} of {cases} damaged streams judged unlike C zlib");
        assert!(
            n == 0 || KNOWN.iter().any(|(k, _)| *k == name),
            "{name} judges {n} damaged streams unlike C zlib, for no known reason"
        );
    }
}
