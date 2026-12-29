#!/usr/bin/env python3
"""Makes the textures of examples/scenes/streetlamp.json: a brick wall and cobblestones.

    python3 scripts/make-bricks.py

Each gets a colour map, a normal map and a height map, which repeat without seams. The
heights are worked out first, and the rest follows from them. Needs nothing but Python.
"""

import math
import random
import struct
import zlib
from multiprocessing import Pool
from pathlib import Path

TEXTURES = Path(__file__).resolve().parent.parent / "examples" / "scenes" / "textures"


def smooth(from_, to, x):
    t = min(max((x - from_) / (to - from_), 0.0), 1.0)
    return t * t * (3 - 2 * t)


def mix(a, b, t):
    return a + (b - a) * t


class Noise:
    """Random hills that repeat after `across` by `up` of them."""

    def __init__(self, seed, across, up):
        rng = random.Random(seed)
        self.across, self.up = across, up
        self.values = [[rng.random() for _ in range(across)] for _ in range(up)]

    def at(self, u, v):
        x, y = u * self.across, v * self.up
        x0, y0 = math.floor(x), math.floor(y)
        fx, fy = smooth(0, 1, x - x0), smooth(0, 1, y - y0)
        low, high = self.values[y0 % self.up], self.values[(y0 + 1) % self.up]
        x0, x1 = x0 % self.across, (x0 + 1) % self.across
        return mix(mix(low[x0], low[x1], fx), mix(high[x0], high[x1], fx), fy)


class Rough:
    """Hills with smaller hills on them, from 0 to 1."""

    def __init__(self, seed, across, up, levels):
        self.levels = [Noise(seed * 100 + i, across << i, up << i) for i in range(levels)]

    def at(self, u, v):
        total = sum(level.at(u, v) / 2**i for i, level in enumerate(self.levels))
        return total / (2 - 2 ** (1 - len(self.levels)))


class Bricks:
    """8 bricks across and 12 rows, 1.8 by 0.9 metres."""

    name, size, metres, relief = "wall", (1024, 512), (1.8, 0.9), 0.035
    COLORS = [(0.36, 0.12, 0.07), (0.42, 0.16, 0.09), (0.30, 0.09, 0.06), (0.46, 0.20, 0.11), (0.22, 0.08, 0.06)]

    def __init__(self):
        rng = random.Random(4)
        self.bricks = {}
        for row in range(12):
            for column in range(8):
                self.bricks[column, row] = {
                    "out": rng.uniform(0.72, 0.95) if rng.random() < 0.85 else rng.uniform(0.5, 0.65),
                    "tilt": (rng.uniform(-0.08, 0.08), rng.uniform(-0.08, 0.08)),
                    "color": rng.choice(self.COLORS),
                    "light": rng.uniform(0.75, 1.2),
                }
        self.wobble = [Rough(1, 32, 16, 3), Rough(2, 32, 16, 3)]
        self.grit, self.pits = Rough(3, 128, 64, 3), Rough(4, 64, 32, 3)
        self.dirt = Rough(5, 8, 4, 5)

    def at(self, u, v):
        """Height from 0 to 1, and colour."""
        # In metres. Edges are not quite straight.
        x = u * 1.8 + (self.wobble[0].at(u, v) - 0.5) * 0.008
        y = v * 0.9 + (self.wobble[1].at(u, v) - 0.5) * 0.008
        row = math.floor(y / 0.075)
        x += 0.1125 * (row % 2)
        column = math.floor(x / 0.225)
        brick = self.bricks[column % 8, row % 12]
        # From the middle of the brick, and how far inside its edge.
        dx, dy = x - (column + 0.5) * 0.225, y - (row + 0.5) * 0.075
        ax, ay = abs(dx) - 0.1065 + 0.008, abs(dy) - 0.0315 + 0.008
        inside = 0.008 - math.hypot(max(ax, 0), max(ay, 0)) - min(max(ax, ay), 0)
        grit, pits, dirt = self.grit.at(u, v), self.pits.at(u, v), self.dirt.at(u, v)
        face = smooth(-0.001, 0.005, inside)
        top = brick["out"] + brick["tilt"][0] * dx / 0.1 + brick["tilt"][1] * dy / 0.03
        top += (grit - 0.5) * 0.10 - smooth(0.66, 0.8, pits) * 0.22
        mortar = 0.12 + (grit - 0.5) * 0.12 + (pits - 0.5) * 0.12
        height = mix(mortar, top, face)
        shade = brick["light"] * (0.7 + 0.6 * grit) * (0.65 + 0.7 * dirt)
        red = [c * shade for c in brick["color"]]
        grey = [c * (0.7 + 0.6 * grit) * (0.7 + 0.5 * dirt) for c in (0.34, 0.31, 0.27)]
        return min(max(height, 0.0), 1.0), [mix(g, r, face) for g, r in zip(grey, red)]


class Cobbles:
    """8 by 8 stones, 1.04 metres wide."""

    name, size, metres, relief = "cobbles", (512, 512), (1.04, 1.04), 0.03

    def __init__(self):
        rng = random.Random(9)
        self.stones = {
            (column, row): {
                "out": rng.uniform(0.7, 0.95),
                "tilt": (rng.uniform(-0.12, 0.12), rng.uniform(-0.12, 0.12)),
                "light": rng.uniform(0.6, 1.25),
                "warm": rng.uniform(0.92, 1.12),
            }
            for row in range(8)
            for column in range(8)
        }
        self.wobble = [Rough(11, 16, 16, 3), Rough(12, 16, 16, 3)]
        self.grit, self.dirt = Rough(13, 64, 64, 3), Rough(14, 4, 4, 5)

    def at(self, u, v):
        x = u * 8 + (self.wobble[0].at(u, v) - 0.5) * 0.35
        y = v * 8 + (self.wobble[1].at(u, v) - 0.5) * 0.35
        row = math.floor(y)
        x += 0.5 * (row % 2)
        column = math.floor(x)
        stone = self.stones[column % 8, row % 8]
        dx, dy = x - column - 0.5, y - row - 0.5
        ax, ay = abs(dx) - 0.45 + 0.14, abs(dy) - 0.45 + 0.14
        inside = 0.14 - math.hypot(max(ax, 0), max(ay, 0)) - min(max(ax, ay), 0)
        grit, dirt = self.grit.at(u, v), self.dirt.at(u, v)
        face = smooth(-0.02, 0.10, inside)
        dome = 1 - 0.5 * (dx * dx + dy * dy)
        top = stone["out"] * dome + stone["tilt"][0] * dx + stone["tilt"][1] * dy + (grit - 0.5) * 0.10
        height = mix(0.08 + grit * 0.12, top, face)
        shade = stone["light"] * (0.75 + 0.5 * grit) * (0.7 + 0.6 * dirt)
        grey = [c * shade for c in (0.17 * stone["warm"], 0.165, 0.165 / stone["warm"])]
        sand = [c * (0.6 + 0.6 * grit) for c in (0.07, 0.06, 0.05)]
        return min(max(height, 0.0), 1.0), [mix(s, g, face) for s, g in zip(sand, grey)]


def srgb(c):
    c = min(max(c, 0.0), 1.0)
    return round(255 * (c * 12.92 if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055))


def row_of(job):
    kind, y = job
    surface = kind()
    width, height = surface.size
    # Rows start at the top in images.
    return [surface.at((x + 0.5) / width, 1 - (y + 0.5) / height) for x in range(width)]


def save(name, size, channels, rows):
    width, height = size

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    # Differences from the row above compress better.
    data, above = b"", bytes(width * channels)
    for row in rows:
        data += b"\x02" + bytes((a - b) % 256 for a, b in zip(row, above))
        above = row
    header = struct.pack(">IIBBBBB", width, height, 8, 2 if channels == 3 else 0, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(data, 9)) + chunk(b"IEND", b"")
    (TEXTURES / f"{name}.png").write_bytes(png)


def main():
    for kind in (Bricks, Cobbles):
        width, height = kind.size
        with Pool() as pool:
            rows = pool.map(row_of, [(kind, y) for y in range(height)], chunksize=8)
        heights = [[h for h, _ in row] for row in rows]
        # How much higher the next pixel is, for each metre to it.
        steep = [kind.relief * n / metres / 2 for n, metres in zip(kind.size, kind.metres)]
        normals = []
        for y in range(height):
            line = []
            for x in range(width):
                right = (heights[y][(x + 1) % width] - heights[y][x - 1]) * steep[0]
                up = (heights[y - 1][x] - heights[(y + 1) % height][x]) * steep[1]
                length = math.sqrt(right * right + up * up + 1)
                line += [round(127.5 + 127.5 * c / length) for c in (-right, -up, 1)]
            normals.append(bytes(line))
        save(f"{kind.name}-color", kind.size, 3, [bytes(srgb(c) for _, color in row for c in color) for row in rows])
        save(f"{kind.name}-height", kind.size, 1, [bytes(round(h * 255) for h in row) for row in heights])
        save(f"{kind.name}-normal", kind.size, 3, normals)


if __name__ == "__main__":
    main()
