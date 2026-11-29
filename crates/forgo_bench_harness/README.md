# forgo_bench_harness

The measuring shared by the library benchmarks
([forgo_lib_toml_bench](../forgo_lib_toml_bench),
[forgo_lib_yaml_bench](../forgo_lib_yaml_bench)), so both measure the same
way. Not published, and not a workspace member: each benchmark crate
builds it from its own lockfile.

| module | what it does |
|---|---|
| `alloc` | a counting global allocator, for the memory binaries only |
| `child` | one measurement per child process; rounds whose order rotates |
| `sample` | inside a child: timed batches, latency percentiles, page faults, threads, a compile-time `Sync` check |
| `machine` | the machine, and the load, power and thermal conditions; waiting for a quiet machine |
| `runs` | a run's results and conditions, saved as JSON |
| `score` | the scoreboard: win, tie or loss on each measurement, with reasons; what keeps runs from being published |
| `table` | markdown tables of saved results |
| `probes` | clean build times and binary sizes of a small program per crate |

Its tests run in the TOML benchmark crate (`tests/harness.rs`).
