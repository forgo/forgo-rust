//! Every implementation of each machine ends in the same state with the
//! same effects, on the streams `quick` times and on short ones.

use forgo_lib_state_bench::{blinky, conn, stream};

#[test]
fn connection_machines_agree() {
    for (n, seed) in [(0, 1), (1, 2), (10, 3), (1000, 4), (100_000, 5)] {
        let events = conn::events(&stream(n, 6, seed));
        let want = conn::hand(&events);
        assert_eq!(conn::ours_trait(&events), want, "trait, {n}");
        assert_eq!(conn::ours_table(&events), want, "table, {n}");
        assert_eq!(conn::statig::run(&events), want, "statig, {n}");
        assert_eq!(
            conn::rust_fsm::run(&conn::rust_fsm::events(&events)),
            want,
            "rust-fsm, {n}"
        );
    }
}

#[test]
fn blinky_machines_agree() {
    for (n, seed) in [(0, 1), (1, 2), (10, 3), (1000, 4), (100_000, 5)] {
        let events = blinky::events(&stream(n, 8, seed));
        let want = blinky::hand(&events);
        assert_eq!(blinky::ours(&events), want, "ours, {n}");
        assert_eq!(blinky::statig::run(&events), want, "statig, {n}");
    }
}
