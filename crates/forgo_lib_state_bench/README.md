# forgo_lib_state_bench

Compares forgo_lib_state with the Rust state machine crates people use,
and with a hand-written `match`. This crate isn't part of the root
workspace. It has its own `[workspace]`, `Cargo.lock` and pinned
toolchain (`rust-toolchain.toml`), so the crates it compares against
never enter the main lockfile.

```bash
cd crates/forgo_lib_state_bench
cargo test --release              # every implementation agrees
cargo run --release --bin quick   # nanoseconds per event, a quick table
```

## The crates

| Crate | Version | What it is |
|---|---|---|
| forgo_lib_state | this repository | a trait, or `table!` |
| statig | 0.4.1 | hierarchical machines from attribute macros |
| rust-fsm | 0.8.0 | flat machines from a DSL macro |
| by hand | — | one `match` in a loop |

## The machines

- **Connection** (flat): 5 states, 6 events, 3 effects, a million
  uniformly random events, so about a third are handled. Every crate.
- **Blinky** (hierarchical): statig's own example. Two LED states inside a
  `blinking` superstate, entry effects on each, a million events, mostly
  timer ticks. By hand, forgo_lib_state and statig; rust-fsm has no
  hierarchy.

`tests/agree.rs` checks that every implementation ends in the same state
with the same effects. `quick` reports the best of 7 runs of each.

## A first run

| Machine | by hand | forgo_lib_state | `table!` | statig | rust-fsm |
|---|--:|--:|--:|--:|--:|
| connection (flat) | 1.56 | 1.57 | 1.57 | 1.59 | 1.56 |
| blinky (hierarchical) | 1.86 | 1.94 | — | 2.14–2.32 | — |

Nanoseconds per event, from `quick` on the development machine. This is
a single quick run, not a careful measurement. On random events, most of
a flat step is a mispredicted branch, which costs every library the same.
