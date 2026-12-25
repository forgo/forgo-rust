# forgo-pngcrypt tests

None needs any data: covers are camera photos simulated at test time
([forgo_lib_stego's](../../forgo_lib_stego/tests/camera/mod.rs), included
by path).

| File | Covers | Needs |
|---|---|---|
| `format.rs` | round trips, every kind of cover and what the output keeps, other keys, tampering, refusals, detection at the default rate, capacity | nothing |
| `cli.rs` | the program as a user runs it: keygen, encrypt, decrypt (by name, to a file, to standard output), mistakes and exit codes, capacity, analyze, the plugin manifest, the config file | a temporary directory |
