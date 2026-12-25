# forgo_lib_bits tests

What each test file covers. None needs any data.

| File | Covers | Needs |
|---|---|---|
| `swar.rs` | each byte test against its byte loop, on every byte at every place and on random words near the bytes searched for; `find` and `rfind` against `position` and `rposition` | nothing |
| `byteset.rs` | every operation against a `[bool; 256]` table; constants; `Debug` | nothing |
| `varint.rs` | LEB128 against the definition; truncated and overflowing numbers | nothing |
