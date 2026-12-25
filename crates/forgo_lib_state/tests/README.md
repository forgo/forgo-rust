# forgo_lib_state tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `hierarchy.rs` | events bubbling to parents and the order of exits, effects and entries: a hand-checked chart, and 3,000 random charts against a reference written from the rules | nothing |
| `table.rs` | every kind of `table!` row, guards in order, bindings, and the recorded rows | nothing |
| `graph.rs` | exploration, the limit, dead ends, unhandled events, unreachable states, Mermaid and DOT output | nothing |
| `testing.rs` | recording and replay, random walks and invariants, coverage | nothing |

The bench crate ([forgo_lib_state_bench](../../forgo_lib_state_bench))
checks the same machines in statig and rust-fsm do the same.
