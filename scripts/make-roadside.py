#!/usr/bin/env python3
"""Makes what stands along the road of examples/scenes/fog.json, and its asphalt:
scripts/make-roadside.py examples/scenes

Only needs Python. Units are metres. The same numbers are drawn each time.
"""
import json
import math
import random
import struct
import sys
import zlib


def unit(a):
    length = math.sqrt(sum(x * x for x in a)) or 1.0
    return [x / length for x in a]


class Plant:
    def __init__(self):
        self.positions, self.normals, self.colors, self.indices = [], [], [], []

    def point(self, position, normal, color):
        self.positions.append([round(x, 3) for x in position])
        self.normals.append([round(x, 3) for x in unit(normal)])
        self.colors.append([round(x, 3) for x in color])
        return len(self.positions) - 1

    def triangle(self, points, normals, colors):
        self.indices += [self.point(*corner) for corner in zip(points, normals, colors)]


def spruce(seed):
    """Whorls of drooping branches, each with twigs on both sides that hang down a little."""
    draw = random.Random(seed)
    plant = Plant()
    height, sides = 7.2, 8
    bark = (0.055, 0.04, 0.03)
    for y0, y1 in ((0, 1.5), (1.5, 4), (4, height)):
        rings = []
        for y in (y0, y1):
            radius = 0.15 * (1 - y / height) + 0.008
            rings.append([plant.point([radius * math.cos(a), y, radius * math.sin(a)], [math.cos(a), 0, math.sin(a)], bark)
                          for a in (2 * math.pi * i / sides for i in range(sides))])
        for i in range(sides):
            a, b, c, d = rings[0][i], rings[0][(i + 1) % sides], rings[1][(i + 1) % sides], rings[1][i]
            plant.indices += [a, c, b, a, d, c]
    y = 0.75
    while y < height - 0.1:
        up = (y - 0.75) / (height - 0.75)
        reach = 1.75 * (1 - up) ** 0.85 + 0.08
        count = round(5 + 5 * (1 - up))
        start = draw.uniform(0, 2 * math.pi)
        for k in range(count):
            angle = start + 2 * math.pi * k / count + draw.uniform(-0.25, 0.25)
            length = reach * draw.uniform(0.72, 1.08)
            out, side = (math.cos(angle), math.sin(angle)), (-math.sin(angle), math.cos(angle))
            base = y + draw.uniform(-0.09, 0.09)
            shade = draw.uniform(0.75, 1.2)

            def at(t, aside=0.0, drop=0.0):
                # Young branches at the top point up; old ones hang, with the ends curling up.
                rise = length * (0.55 * up * t - 0.42 * (1 - up) * t + 0.2 * t * t)
                return [out[0] * length * t + side[0] * aside, base + rise - drop, out[1] * length * t + side[1] * aside]

            def color(t):
                light = shade * (0.3 + 0.7 * t)
                return (0.032 * light, 0.07 * light, 0.038 * light)

            twigs = max(3, round(length * 9))
            for i in range(twigs):
                t = 0.12 + 0.86 * i / twigs
                long = (0.4 * length * (1 - t) + 0.09) * draw.uniform(0.75, 1.2)
                half = 0.055 / length + 0.02
                for way in (1, -1):
                    tip = at(min(t + long * 0.7 / length, 1.06), way * long, long * draw.uniform(0.15, 0.5))
                    normal = [out[0] * 0.6 + side[0] * way * 0.4, 0.8, out[1] * 0.6 + side[1] * way * 0.4]
                    plant.triangle([at(t - half), at(t + half), tip], [normal] * 3, [color(t * 0.6), color(t * 0.6), color(t + 0.25)])
        y += 0.21 - 0.08 * up
    return plant


def grass(seed):
    """Two by two metres of blades, in tufts."""
    draw = random.Random(seed)
    plant = Plant()
    for _ in range(95):
        x, z, tall = draw.uniform(-1, 1), draw.uniform(-1, 1), draw.uniform(0.09, 0.26)
        dry = draw.random() ** 3
        for _ in range(9):
            a, lean = draw.uniform(0, 2 * math.pi), draw.uniform(0.1, 0.7)
            foot = [x + draw.uniform(-0.05, 0.05), 0.0, z + draw.uniform(-0.05, 0.05)]
            high = tall * draw.uniform(0.6, 1.1)
            tip = [foot[0] + math.cos(a) * lean * high, high, foot[2] + math.sin(a) * lean * high]
            wide = [-math.sin(a) * 0.007, 0, math.cos(a) * 0.007]
            light = draw.uniform(0.7, 1.2)
            green = [light * (p + (q - p) * dry) for p, q in zip((0.055, 0.085, 0.03), (0.17, 0.14, 0.07))]
            plant.triangle(
                [[p + q for p, q in zip(foot, wide)], [p - q for p, q in zip(foot, wide)], tip],
                [[math.cos(a) * 0.4, 1, math.sin(a) * 0.4]] * 3,
                [[0.45 * c for c in green]] * 2 + [green],
            )
    return plant


def write_glb(path, name, plant):
    data, views, accessors = bytearray(), [], []

    def add(values, form, number, kind, target, **more):
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": struct.calcsize(f"<{len(values)}{form}"), "target": target})
        data.extend(struct.pack(f"<{len(values)}{form}", *values))
        size = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[kind]
        accessors.append({"bufferView": len(views) - 1, "componentType": number, "count": len(values) // size, "type": kind, **more})
        data.extend(b"\0" * (-len(data) % 4))
        return len(accessors) - 1

    flat = [x for p in plant.positions for x in p]
    bounds = [[f(flat[k::3]) for k in range(3)] for f in (min, max)]
    attributes = {
        "POSITION": add(flat, "f", 5126, "VEC3", 34962, min=bounds[0], max=bounds[1]),
        "NORMAL": add([x for n in plant.normals for x in n], "f", 5126, "VEC3", 34962),
        "COLOR_0": add([round(min(x, 1) * 65535) for c in plant.colors for x in [*c, 1]], "H", 5123, "VEC4", 34962, normalized=True),
    }
    corners = add(plant.indices, "H", 5123, "SCALAR", 34963)
    document = {
        "asset": {"version": "2.0", "generator": "scripts/make-roadside.py"},
        "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": name, "mesh": 0}],
        "meshes": [{"primitives": [{"attributes": attributes, "indices": corners, "material": 0}]}],
        "materials": [{"name": name, "doubleSided": True, "pbrMetallicRoughness": {"roughnessFactor": 0.85, "metallicFactor": 0}}],
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(data)}],
    }
    text = json.dumps(document, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    with open(path, "wb") as file:
        file.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(data)))
        file.write(struct.pack("<I4s", len(text), b"JSON") + text)
        file.write(struct.pack("<I4s", len(data), b"BIN\0") + data)


def write_png(path, size, rows, channels):
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", size, size, 8, {1: 0, 3: 2}[channels], 0, 0, 0)
    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header))
        file.write(chunk(b"IDAT", zlib.compress(b"".join(b"\0" + bytes(row) for row in rows), 9)) + chunk(b"IEND", b""))


def noise(size, cells, draw):
    """Smooth noise from 0 to 1 that repeats."""
    grid = [[draw.random() for _ in range(cells)] for _ in range(cells)]
    steps = []
    for i in range(size):
        x = i * cells / size
        t = x % 1
        steps.append((int(x), (int(x) + 1) % cells, t * t * (3 - 2 * t)))
    rows = []
    for a, b, v in steps:
        line = [p + (q - p) * v for p, q in zip(grid[a], grid[b])]
        rows.append([line[c] + (line[d] - line[c]) * u for c, d, u in steps])
    return rows


def asphalt(folder):
    """Three by three metres: stones in tar, with worn and patchy places."""
    draw = random.Random(7)
    size = 512
    stones, grit = noise(size, 170, draw), noise(size, 256, draw)
    patches, blotches = noise(size, 5, draw), noise(size, 17, draw)
    rows, heights = [], []
    for y in range(size):
        height = [0.65 * a + 0.35 * b for a, b in zip(stones[y], grit[y])]
        heights.append(height)
        rows.append([
            round(255 * min(1, 0.5 + 0.3 * h + 0.2 * p + 0.1 * b))
            for h, p, b in zip(height, patches[y], blotches[y])
        ])
    write_png(f"{folder}/asphalt-color.png", size, rows, 1)
    bumps = []
    for y in range(size):
        row = []
        for x in range(size):
            # Green is up, and rows go down.
            across = heights[y][x - 1] - heights[y][(x + 1) % size]
            up = heights[(y + 1) % size][x] - heights[y - 1][x]
            row += [round(127.5 + 127.5 * n) for n in unit([across, up, 1.3])]
        bumps.append(row)
    write_png(f"{folder}/asphalt-normal.png", size, bumps, 3)


if __name__ == "__main__":
    write_glb(f"{sys.argv[1]}/models/spruce.glb", "spruce", spruce(3))
    write_glb(f"{sys.argv[1]}/models/grass.glb", "grass", grass(5))
    asphalt(f"{sys.argv[1]}/textures")
