# Compliance

The generators follow their authors' reference code, and the derived draws
follow their papers. The tests check both:

| Check | Rule | Result |
|---|---|---|
| xoshiro256\*\* | Blackman and Vigna's `xoshiro256starstar.c`: outputs, and `jump` | the reference's outputs from state [1, 2, 3, 4], checked against an independent implementation; the same 10,000 numbers as rand_xoshiro from 8 seeds, a raw state and after three jumps ([bench](../forgo_lib_rand_bench)) |
| SplitMix64 | Steele, Lea and Flood's `splitmix64.c`, also used to seed xoshiro | its first output from 0 (`0xe220a8397b1dcdaf`); the same numbers as rand_xoshiro |
| XorShift64, XorShift64\* | Marsaglia (13, 7, 17); Vigna (12, 25, 27, × `0x2545F4914F6CDD1D`) | the first output from 1 |
| Mmix | Knuth's MMIX LCG (× 6364136223846793005 + 1442695040888963407) | the first output from 0 |
| Unbiased ranges | Lemire, "Fast Random Integer Generation in an Interval" (2019) | a scripted stream forces rejection where it must happen (n = 3, n = 2⁶³ + 1) and not elsewhere; chi-square over small ranges |
| Floats | 53 random bits × 2⁻⁵³, so [0, 1) | 0 from an all-zero draw and below 1 from an all-ones draw; chi-square over bins; for Box–Muller, mean 0, variance 1 and 68.27% within one deviation |
| Shuffle | Fisher–Yates (Durstenfeld) | all 24 orders of 4 items, equally likely by chi-square |
| Permutation | Feistel network, 8 rounds, cycle walking | a permutation of `0..n` at every n from 0 to 300, and at 1,000, 4,096, 4,097 and 5,000 |
| Streams never change | — | a pinned stream of every draw in `tests/streams.txt` |
