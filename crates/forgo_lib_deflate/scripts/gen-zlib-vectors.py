#!/usr/bin/env python3
"""Record what zlib itself writes, for tests/zlib.rs.

Usage: scripts/gen-zlib-vectors.py [DEST]
  DEST defaults to tests/zlib-data next to this crate.

Each input is generated from a fixed recipe that tests/common/inputs.rs
repeats exactly, so only zlib's output is stored. For each input and each
zlib setting below, DEST gets `<input>.<setting>.<format>` (format: raw,
zlib or gz), and `MANIFEST` lists every file with its input's length and
CRC-32, the setting, and the zlib version that wrote it.
"""

import os
import sys
import zlib

MASK = (1 << 64) - 1


def lcg(seed):
    """A 64-bit LCG (Knuth's MMIX constants): its top bytes."""
    x = seed
    while True:
        x = (x * 6364136223846793005 + 1442695040888963407) & MASK
        yield x


def random_bytes(seed, n):
    g = lcg(seed)
    return bytes(next(g) >> 56 for _ in range(n))


WORDS = (
    "the of and to in is was that for it with as his on be at by had are "
    "but from or have an they which one you were all her she there would "
    "their we him been has when who will no more if out so up said what "
    "its about than into them can only other time new some could these two "
    "may first then do any like my now over such our man me even most made "
    "after also did many off before must well back through years where much "
    "your way down should because each just those people how too little "
    "state good very make world still see own men work long here get both "
    "between life being under never day same another know while last might"
).split()


def text(seed, n):
    g = lcg(seed)
    out = bytearray()
    col = 0
    while len(out) < n:
        x = next(g)
        w = WORDS[(x >> 33) % len(WORDS)]
        if (x >> 20) % 17 == 0:
            w = w.capitalize()
        out += w.encode()
        col += len(w) + 1
        if (x >> 12) % 13 == 0:
            out += b"."
        if col > 70:
            out += b"\n"
            col = 0
        else:
            out += b" "
    return bytes(out[:n])


def runs(n):
    return bytes(((i // 37) * 11 + (i // 5) % 3) % 256 for i in range(n))


def far(seed):
    # Text, then the same text again: matches 20000 back (zlib
    # matches at most 32768 - 262 back, its window less MIN_LOOKAHEAD).
    block = text(seed, 20000)
    return block + block


def skewed(seed, n):
    # Symbol k with probability about 2^-(k+1): codes as long as 15 bits.
    g = lcg(seed)
    out = bytearray()
    for _ in range(n):
        x = next(g) >> 16
        k = 0
        while x & 1 and k < 47:
            x >>= 1
            k += 1
        out.append(k)
    return bytes(out)


INPUTS = {
    "empty": lambda: b"",
    "byte": lambda: b"a",
    "text": lambda: text(1, 15000),
    "random": lambda: random_bytes(2, 8000),
    "runs": lambda: runs(10000),
    "far": lambda: far(3),
    "skewed": lambda: skewed(4, 20000),
}

# (name, level, strategy, memLevel, window bits)
SETTINGS = [
    ("l0", 0, zlib.Z_DEFAULT_STRATEGY, 8, 15),
    ("l1", 1, zlib.Z_DEFAULT_STRATEGY, 8, 15),
    ("l6", 6, zlib.Z_DEFAULT_STRATEGY, 8, 15),
    ("l9", 9, zlib.Z_DEFAULT_STRATEGY, 8, 15),
    ("filtered", 6, zlib.Z_FILTERED, 8, 15),
    ("huffman", 6, zlib.Z_HUFFMAN_ONLY, 8, 15),
    ("rle", 6, zlib.Z_RLE, 8, 15),
    ("fixed", 6, zlib.Z_FIXED, 8, 15),
    ("mem1", 9, zlib.Z_DEFAULT_STRATEGY, 1, 15),
    ("window9", 9, zlib.Z_DEFAULT_STRATEGY, 8, 9),
]

FORMATS = {"raw": -1, "zlib": 0, "gz": 16}

# Inputs that don't compress much get the main levels alone.
BULKY = {"random"}


def pack(data, level, strategy, mem, wbits, fmt):
    if fmt == "raw":
        w = -wbits
    elif fmt == "zlib":
        w = wbits
    else:
        w = wbits + 16
    c = zlib.compressobj(level, zlib.DEFLATED, w, mem, strategy)
    return c.compress(data) + c.flush()


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    dest = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "tests", "zlib-data")
    os.makedirs(dest, exist_ok=True)
    lines = [f"# zlib {zlib.ZLIB_RUNTIME_VERSION}: file input-length input-crc32 setting"]
    for name, make in INPUTS.items():
        data = make()
        crc = zlib.crc32(data)
        for setting, level, strategy, mem, wbits in SETTINGS:
            # Every setting as raw DEFLATE; the wrappers once each, at l6
            # and l9.
            for fmt in FORMATS:
                if fmt != "raw" and setting not in ("l6", "l9"):
                    continue
                if wbits == 9 and level == 9 and fmt != "raw":
                    continue
                if name in BULKY and setting not in ("l0", "l6", "l9"):
                    continue
                # Stored blocks are the input again: small inputs suffice.
                if setting == "l0" and len(data) > 10000:
                    continue
                out = pack(data, level, strategy, mem, wbits, fmt)
                if zlib.decompress(out, {"raw": -15, "zlib": 15, "gz": 31}[fmt]) != data:
                    raise SystemExit(f"zlib round trip failed: {name} {setting} {fmt}")
                file = f"{name}.{setting}.{fmt}"
                with open(os.path.join(dest, file), "wb") as f:
                    f.write(out)
                lines.append(f"{file} {len(data)} {crc:08x} {setting}")
    with open(os.path.join(dest, "MANIFEST"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"wrote {len(lines) - 1} streams to {dest}")


if __name__ == "__main__":
    main()
