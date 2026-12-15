//! Before and after: the same measurements with two builds of `measure`
//! (see `forgo_bench_harness::ab`).

fn main() {
    std::process::exit(forgo_bench_harness::ab::main());
}
