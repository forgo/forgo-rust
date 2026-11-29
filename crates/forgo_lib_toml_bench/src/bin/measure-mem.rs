//! One memory measurement, with the counting allocator installed: run by
//! `report` (see `forgo_lib_toml_bench::measure`).

#[global_allocator]
static ALLOC: forgo_bench_harness::alloc::Counting = forgo_bench_harness::alloc::Counting;

fn main() {
    forgo_lib_toml_bench::measure::main();
}
