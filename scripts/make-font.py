#!/usr/bin/env python3
"""Writes the font that tests use: crates/rust3d-overlay/tests/boxes.ttf

Every glyph is a rectangle at round coordinates in an em of 1000 units, so that tests can
work out by hand which pixels it covers and how wide text is. Uses only Python itself.
"""

import struct
from pathlib import Path

ASCENT, DESCENT = 800, 200

# Character, advance, and the rectangle: left, bottom, right, top.
GLYPHS = [
    (None, 500, (0, 0, 400, 700)),  # what is missing
    (" ", 300, None),
    ("-", 400, (0, 300, 400, 400)),
    ("A", 1000, (0, 0, 1000, 800)),
    ("T", 600, (0, 0, 600, 700)),
    ("V", 600, (100, 0, 500, 700)),
    ("g", 600, (0, -200, 500, 500)),
    ("i", 200, (50, 0, 150, 700)),
    ("o", 500, (0, 0, 500, 500)),
    (chr(0x2026), 900, (0, 0, 900, 100)),  # ellipsis
]
# Pairs that move together, by how much.
KERNING = {("A", "V"): -200, ("T", "o"): -100}


def pack(form, *values):
    return struct.pack(">" + form, *values)


def pad(data):
    return data + bytes(-len(data) % 4)


def outline(box):
    if box is None:
        return b""
    left, bottom, right, top = box
    corners = [(left, bottom), (left, top), (right, top), (right, bottom)]
    data = pack("hhhhh", 1, left, bottom, right, top) + pack("HH", 3, 0) + bytes([1] * 4)
    for axis in (0, 1):
        previous = 0
        for corner in corners:
            data += pack("h", corner[axis] - previous)
            previous = corner[axis]
    return pad(data)


def cmap():
    mapped = [(ord(c), i) for i, (c, _, _) in enumerate(GLYPHS) if c]
    segments = [(code, code, glyph - code) for code, glyph in mapped] + [(0xFFFF, 0xFFFF, 1)]
    count = len(segments)
    power = 2 ** (count.bit_length() - 1)
    body = pack("HHHH", count * 2, power * 2, power.bit_length() - 1, (count - power) * 2)
    body += b"".join(pack("H", end) for _, end, _ in segments) + pack("H", 0)
    body += b"".join(pack("H", start) for start, _, _ in segments)
    body += b"".join(pack("H", delta % 65536) for _, _, delta in segments)
    body += pack("H", 0) * count
    table = pack("HHH", 4, len(body) + 6, 0) + body
    return pack("HH", 0, 1) + pack("HHI", 3, 1, 12) + table


def gpos():
    """One lookup, that adjusts pairs of glyphs."""
    index = {c: i for i, (c, _, _) in enumerate(GLYPHS)}
    firsts = sorted({index[a] for a, _ in KERNING})
    sets = []
    for first in firsts:
        pairs = sorted((index[b], by) for (a, b), by in KERNING.items() if index[a] == first)
        sets.append(pack("H", len(pairs)) + b"".join(pack("Hh", *pair) for pair in pairs))
    offsets, at = [], 10 + 2 * len(sets)
    for data in sets:
        offsets.append(at)
        at += len(data)
    coverage = pack("HH", 1, len(firsts)) + b"".join(pack("H", g) for g in firsts)
    pairs = pack("HHHHH", 1, at, 4, 0, len(sets))
    pairs += b"".join(pack("H", offset) for offset in offsets) + b"".join(sets) + coverage
    lookups = pack("HH", 1, 4) + pack("HHHH", 2, 0, 1, 8) + pairs
    language = pack("HHHH", 0, 0xFFFF, 1, 0)
    scripts = pack("H", 2) + b"DFLT" + pack("H", 14) + b"latn" + pack("H", 14)
    scripts += pack("HH", 4, 0) + language
    features = pack("H", 1) + b"kern" + pack("H", 8) + pack("HHH", 0, 1, 0)
    at_features = 10 + len(scripts)
    at_lookups = at_features + len(features)
    return pack("HHHHH", 1, 0, 10, at_features, at_lookups) + scripts + features + lookups


def fvar():
    """One axis, on which 400 is the default and 800 the most."""
    axis = b"wght" + pack("iii", 400 << 16, 400 << 16, 800 << 16) + pack("HH", 0, 2)
    return pack("HHHHHHHH", 1, 0, 16, 2, 1, len(axis), 0, 8) + axis


def gvar():
    """At a weight of 800, the right side of "o" is 100 further."""
    # The corners as in `outline`, and four points for the metrics.
    across = [0, 0, 100, 100, 0, 100, 0, 0]
    # All points; eight words; eight zeros.
    deltas = b"\0" + pack("B8h", 0x47, *across) + pack("B", 0x87)
    o = pack("HHHHh", 1, 10, len(deltas), 0xA000, 1 << 14) + deltas
    o += bytes(len(o) % 2)
    at = [i for i, (c, _, _) in enumerate(GLYPHS) if c == "o"][0]
    offsets = b"".join(pack("I", len(o) if i > at else 0) for i in range(len(GLYPHS) + 1))
    start = 20 + len(offsets)
    return pack("HHHHIHHI", 1, 0, 1, 0, start, len(GLYPHS), 1, start) + offsets + o


def name():
    texts = {1: "Rust3d Boxes", 2: "Regular", 4: "Rust3d Boxes", 6: "Rust3dBoxes"}
    records, strings = b"", b""
    for key, text in texts.items():
        text = text.encode("utf-16-be")
        records += pack("HHHHHH", 3, 1, 0x409, key, len(text), len(strings))
        strings += text
    return pack("HHH", 0, len(texts), 6 + len(records)) + records + strings


def checksum(data):
    data = pad(data)
    return sum(struct.unpack(f">{len(data) // 4}I", data)) % 2**32


def main():
    outlines = [outline(box) for _, _, box in GLYPHS]
    offsets = [sum(map(len, outlines[:i])) for i in range(len(outlines) + 1)]
    boxes = [box for _, _, box in GLYPHS if box]
    bounds = [f(box[i] for box in boxes) for i, f in enumerate((min, min, max, max))]
    widest = max(advance for _, advance, _ in GLYPHS)
    count = len(GLYPHS)
    tables = {
        b"GPOS": gpos(),
        b"OS/2": pack("HhHHH", 4, 550, 400, 5, 0)
        + pack("10h", 600, 600, 0, 0, 600, 600, 0, 300, 50, 250)
        + pack("h", 0) + bytes(10) + pack("4I", 1, 0, 0, 0) + b"R3D "
        + pack("HHH", 64, 32, 0x2026) + pack("hhh", ASCENT, -DESCENT, 0)
        + pack("HH", ASCENT, DESCENT) + pack("II", 1, 0)
        + pack("hhHHH", 500, 700, 0, 32, 2),
        b"cmap": cmap(),
        b"fvar": fvar(),
        b"glyf": b"".join(outlines),
        b"gvar": gvar(),
        b"head": pack("IIIIHH", 0x10000, 0x10000, 0, 0x5F0F3CF5, 3, 1000) + bytes(16)
        + pack("4h", *bounds) + pack("HHhhh", 0, 8, 2, 1, 0),
        b"hhea": pack("Ihhh", 0x10000, ASCENT, -DESCENT, 0) + pack("H", widest)
        + pack("hhh", 0, 0, bounds[2]) + pack("hhh", 1, 0, 0) + bytes(10) + pack("H", count),
        b"hmtx": b"".join(pack("Hh", advance, box[0] if box else 0) for _, advance, box in GLYPHS),
        b"loca": b"".join(pack("I", offset) for offset in offsets),
        b"maxp": pack("IH", 0x10000, count) + pack("13H", 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": name(),
        b"post": pack("IIhhIIIII", 0x30000, 0, -100, 50, 0, 0, 0, 0, 0),
    }
    power = 2 ** (len(tables).bit_length() - 1)
    directory = pack("IHHHH", 0x10000, len(tables), power * 16, power.bit_length() - 1,
                     (len(tables) - power) * 16)
    at, data, head_at = 12 + 16 * len(tables), b"", 0
    for tag, table in sorted(tables.items()):
        head_at = at if tag == b"head" else head_at
        directory += tag + pack("III", checksum(table), at, len(table))
        data += pad(table)
        at += len(pad(table))
    font = bytearray(directory + data)
    font[head_at + 8:head_at + 12] = pack("I", (0xB1B0AFBA - checksum(bytes(font))) % 2**32)
    path = Path(__file__).parent.parent / "crates/rust3d-overlay/tests/boxes.ttf"
    path.parent.mkdir(exist_ok=True)
    path.write_bytes(font)
    print(f"Wrote {path} ({len(font)} bytes)")


main()
