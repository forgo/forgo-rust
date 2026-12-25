# Compliance

Every kernel is checked against the plain loop it replaces:

| Check | Rule | Result |
|---|---|---|
| `eq`, `less_than`, `control` | the lowest flag is the first byte the loop finds | every byte value at each of the 8 places among 6 fill bytes, and 200,000 random words of bytes next to the ones searched for (where borrows happen) |
| `zero_exact`, `eq_exact`, `non_ascii`, `continuation` | every byte flagged exactly as the loop says | the same words |
| `first`, `last`, `below`, `word` | the byte indexes; `word` only with eight bytes | every place, and slices too short or past the end |
| `find`, `rfind` | the same index as `position` and `rposition` | 5,000 random slices of every length to 99, from 8 starting places each |
| `ByteSet` | the same answers as a `[bool; 256]` table, for `contains`, `len`, the set operations, subsets, iteration and every constructor | 2,000 random sets of every density |
| LEB128 | the definition: seven bits a byte, lowest first, the high bit on every byte but the last | every power of two and its neighbours, and 100,000 random numbers; truncated input, an 11th byte and a 10th byte past bit 63 rejected |
