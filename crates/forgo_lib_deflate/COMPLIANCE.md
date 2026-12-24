# Compliance

DEFLATE has no official test suite. Its specification is RFC 1951, and in
practice its definition is zlib: what zlib writes must be read, and what it
rejects should be rejected. So this crate is checked against zlib itself,
both ways:

| Check | Against | Result |
|---|---|---|
| Decoding | 88 streams written by zlib 1.2.12: 7 inputs at levels 0, 1, 6 and 9, the filtered, Huffman-only, RLE and fixed strategies, memory level 1 (many small blocks) and a 512-byte window, as raw DEFLATE, zlib and gzip | all decode to their input |
| Encoding | zlib (Python's) decoding our streams: 11 inputs × levels 0–9 × raw, zlib and gzip (330 streams), with a match at the full 32,768-byte distance, stored data over 65,535 bytes, and 400 KB of text in many blocks | all accepted, byte for byte |
| Size | zlib's output at the same level, on the same inputs | level 1: 10.2% smaller; level 6: 0.3% smaller; level 9: the same; level 10 (`OPTIMAL`): smaller still |
| Rejection | streams built bit by bit for each error, after zlib's rules (below) | each rejected, with its kind |
| Robustness | 200,000 random inputs, every prefix of the small streams, 300 flipped bits in each stream | no panic; no truncated stream accepted |

## Decoding

`decompress` reads RFC 1951 as zlib's `inflate` reads it, including where
the RFC leaves room:

- **Incomplete codes.** A literal/length or distance code may be incomplete
  only when it is a single code of one bit (or, for distances, has no codes
  at all), as zlib allows; the code-length code must be complete.
  Over-subscribed codes are always rejected.
- **Reserved symbols.** HLIT and HDIST may declare lengths for literal/length
  symbols 286–287 and distance symbols 30–31, as zlib accepts; decoding one
  of them is an error.
- **Distances** may reach back to the start of the output, never before it,
  up to 32,768 bytes.
- **No end-of-block code** in a dynamic block is rejected when the block's
  codes are read, as zlib does.

zlib's header (RFC 1950) must name method 8 with a window of at most 32 KiB
and pass its check bits; a preset dictionary is reported as unsupported.
The Adler-32 trailer is checked. gzip (RFC 1952) members may carry every
optional field (FEXTRA, FNAME, FCOMMENT, FHCRC, whose CRC is checked);
reserved flags are rejected; each member's CRC-32 and length are checked;
members in a row decode to their data joined, as `gzip -d` does.

**What a checksum can't see.** zlib's Adler-32 misses some changes that a
damaged stream can make: a match moved to other bytes can change them by
(−1, +2, −1), which leaves both of its sums as they were. The robustness
test found such a stream; zlib accepts it too. gzip's CRC-32 catches every
change of up to 32 bits in a row. Neither is protection against deliberate
changes: that takes a MAC or an AEAD.

## Encoding

Levels 1 to 3 match greedily from a hash table of four-byte hashes whose
buckets hold the latest 2, 4 or 8 positions, as libdeflate's fastest
level does; only the first 16 positions of a match are entered. Levels 4 to
9 follow zlib's design, with two changes from libdeflate's. They use hash
chains over a 32 KiB window, and zlib's settings for each level (chain
length, lazy matching, the "nice" and "good" lengths). The chains
hash four bytes, not three, so they hold far fewer candidates that can't
match; three-byte matches come from a table of the latest position for each
three-byte hash, and are taken only when they are at most 4,096 bytes back
(zlib's rule) and cost fewer bits than their three literals under the last
block's codes.

Level 10 parses optimally, after zopfli: for each 128 KiB of input it finds
every match worth having at every position (along 1,024 links of the hash
chains, and the nearest three-byte match), then the cheapest path through
them under the code lengths the last path would get, over four passes from
each of two starts: a greedy path, and literals alone. The second start
matters: from the greedy one, prices keep the matches it took, and on data
whose literals code cheaply (filtered image rows) that gets stuck 7% above
what literals alone reach. The cheapest path found is split into blocks
wherever two cost fewer bits than one.

Below level 10, each block of 16,384 symbols is written in whichever
of its three forms is smallest: stored, fixed codes, or dynamic codes, whose
lengths are limited to 15 bits (7 for the code-length code) and always form
a complete code, so that every decoder accepts them. Output is
deterministic: the same data and level always give the same bytes, and gzip
headers carry no name, a modification time of 0 and the operating system
"unknown".

## Speed

[forgo_lib_deflate_bench](../forgo_lib_deflate_bench) measures speed,
size and memory against C zlib, zlib-rs, miniz_oxide, libdeflate and
fdeflate, on six Silesia corpus files and PNG rows.
