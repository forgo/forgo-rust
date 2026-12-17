//! One memory measurement, with the counting allocator installed: run by
//! `report` (see `forgo_lib_syntax_highlight_bench::measure`).

#[global_allocator]
static ALLOC: forgo_bench_harness::alloc::Counting = forgo_bench_harness::alloc::Counting;

fn main() {
    forgo_lib_syntax_highlight_bench::count_tree_sitter();
    forgo_lib_syntax_highlight_bench::measure::main();
}
