#!/usr/bin/env python3
"""Generates crates/vt/src/unicode_data.rs from the Unicode Character
Database, so that every width and grapheme property the engine uses comes
from one published version of Unicode.

    python3 crates/vt/tools/unicode.py <ucd-directory> > crates/vt/src/unicode_data.rs

The directory holds, from https://www.unicode.org/Public/UCD/latest/ucd/:
ReadMe.txt, EastAsianWidth.txt, DerivedCoreProperties.txt,
extracted/DerivedGeneralCategory.txt, auxiliary/GraphemeBreakProperty.txt,
emoji/emoji-data.txt and emoji/emoji-variation-sequences.txt, all side by
side.

A width is what a terminal gives a code point that starts a grapheme
cluster: 2 for East Asian Wide and Fullwidth ones, 0 for those that only
ever extend a cluster (combining marks, joiners, variation selectors) and
for invisible controls, 1 for the rest. Prepend characters and Hangul vowel
and trailing jamo take 1, not 0: alone they need a cell, and in a cluster
the widest code point decides. Emoji modifiers (skin tones) take 2, as
emoji do, though they extend a cluster.
"""

import os
import re
import sys

N = 0x110000
GCB = ["Other", "CR", "LF", "Control", "Extend", "ZWJ", "Regional_Indicator", "Prepend",
       "SpacingMark", "L", "V", "T", "LV", "LVT"]
INCB = {"None": 0, "Linker": 1, "Consonant": 2, "Extend": 3}


def ranges(path, keep=lambda fields: True):
    """Yields (first, last, fields) for each data line of a UCD file."""
    for line in open(path, encoding="utf-8"):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        fields = [f.strip() for f in line.split(";")]
        first, _, last = fields[0].partition("..")
        first = int(first, 16)
        last = int(last, 16) if last else first
        if keep(fields):
            yield first, last, fields[1:]


def missing(path):
    """Yields (first, last, value) for each @missing line: the defaults."""
    for line in open(path, encoding="utf-8"):
        m = re.match(r"#\s*@missing:\s*([0-9A-F]+)\.\.([0-9A-F]+)\s*;\s*(\w+)", line)
        if m:
            yield int(m.group(1), 16), int(m.group(2), 16), m.group(3)


def main(ucd):
    version = re.search(r"version (\d+\.\d+\.\d+)", open(os.path.join(ucd, "ReadMe.txt")).read()).group(1)
    eaw = ["N"] * N
    for first, last, value in missing(os.path.join(ucd, "EastAsianWidth.txt")):
        eaw[first:last + 1] = [value] * (last - first + 1)
    for first, last, fields in ranges(os.path.join(ucd, "EastAsianWidth.txt")):
        eaw[first:last + 1] = [fields[0]] * (last - first + 1)
    category = ["Cn"] * N
    for first, last, fields in ranges(os.path.join(ucd, "DerivedGeneralCategory.txt")):
        category[first:last + 1] = [fields[0]] * (last - first + 1)
    ignorable = [False] * N
    incb = [0] * N
    for first, last, fields in ranges(os.path.join(ucd, "DerivedCoreProperties.txt")):
        if fields[0] == "Default_Ignorable_Code_Point":
            ignorable[first:last + 1] = [True] * (last - first + 1)
        elif fields[0] == "InCB":
            incb[first:last + 1] = [INCB[fields[1]]] * (last - first + 1)
    gcb = [0] * N
    for first, last, fields in ranges(os.path.join(ucd, "GraphemeBreakProperty.txt")):
        gcb[first:last + 1] = [GCB.index(fields[0])] * (last - first + 1)
    pictographic = [False] * N
    modifier = [False] * N
    for first, last, fields in ranges(os.path.join(ucd, "emoji-data.txt")):
        if fields[0] == "Extended_Pictographic":
            pictographic[first:last + 1] = [True] * (last - first + 1)
        elif fields[0] == "Emoji_Modifier":
            modifier[first:last + 1] = [True] * (last - first + 1)
    # Code points that U+FE0F turns into emoji: shown two columns wide.
    variation = [False] * N
    for line in open(os.path.join(ucd, "emoji-variation-sequences.txt"), encoding="utf-8"):
        fields = line.split("#", 1)[0].split(";")
        if len(fields) > 1 and fields[0].split()[1:] == ["FE0F"]:
            variation[int(fields[0].split()[0], 16)] = True

    def width(c):
        kind = GCB[gcb[c]]
        if kind in ("Prepend", "V", "T"):
            return 1
        if modifier[c]:  # Skin tones extend a cluster, and widen it.
            return 2
        combining = category[c] in ("Mn", "Me") or kind in ("Extend", "ZWJ")
        if eaw[c] in ("W", "F") and not combining:
            return 2
        if combining or category[c] in ("Cf", "Cc", "Zl", "Zp", "Cs") or ignorable[c]:
            return 0
        return 1

    # A symbol, or a character of private use, such as an icon: drawn
    # wider than its cell, it may go on into a blank after it.
    symbol = [category[c] in ("Sm", "Sc", "Sk", "So", "Co") for c in range(N)]

    # Eleven bits a code point: width (2), grapheme break (4),
    # Extended_Pictographic (1), InCB (2), an emoji variation (1), a
    # symbol (1).
    props = [width(c) | gcb[c] << 2 | pictographic[c] << 6 | incb[c] << 7 | variation[c] << 9 | symbol[c] << 10 for c in range(N)]
    starts = [0] + [c for c in range(1, N) if props[c] != props[c - 1]]

    out = sys.stdout
    out.write(f"""//! Unicode {version}, from the Unicode Character Database. Generated by
//! `tools/unicode.py`: do not edit. Unicode's data is used under the
//! Unicode License v3: see LICENSE-UNICODE at the root of the repository.

/// The version of Unicode the tables follow.
pub const VERSION: &str = "{version}";

/// Runs of code points that share their properties, each `first << 11 |
/// properties`, sorted: a run lasts until the next one starts. The eleven
/// bits of properties are the width (two bits), the grapheme cluster
/// break (four), Extended_Pictographic (one), Indic_Conjunct_Break (two),
/// whether U+FE0F makes an emoji of it (one) and whether it is a symbol or
/// of private use (one).
pub(crate) static RUNS: [u32; {len(starts)}] = [
""")
    for i in range(0, len(starts), 8):
        out.write("    " + " ".join(f"0x{s << 11 | props[s]:08x}," for s in starts[i:i + 8]) + "\n")
    out.write("];\n")


if __name__ == "__main__":
    main(sys.argv[1])
