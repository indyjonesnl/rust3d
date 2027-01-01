#!/usr/bin/env python3
"""Makes the cars of examples/scenes/fog.json: scripts/make-car.py examples/scenes/models

Only needs Python. The car looks along +Z and stands on the ground; units are metres.
"""
import json
import math
import struct
import sys

LENGTH, WIDTH = 4.3, 1.78
AXLES, WHEEL = (1.33, -1.28), 0.33


def mix(a, b, t):
    return a + (b - a) * t


def curve(points, x):
    """Smoothly through (x, y) pairs with ascending x."""
    if x <= points[0][0]:
        return points[0][1]
    for (x0, y0), (x1, y1) in zip(points, points[1:]):
        if x <= x1:
            t = (x - x0) / (x1 - x0)
            return mix(y0, y1, t * t * (3 - 2 * t))
    return points[-1][1]


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    length = math.sqrt(sum(x * x for x in a)) or 1.0
    return [x / length for x in a]


class Car:
    def __init__(self):
        # (name, material) -> positions, normals, indices
        self.parts = {}

    def part(self, name, material):
        return self.parts.setdefault((name, material), ([], [], []))

    def grid(self, rows, look, name="body", closed=False, flip=False):
        """A smooth surface through rows of points. look(row, column) names the material of a
        cell, or is None for a hole."""
        height, width = len(rows), len(rows[0])
        normals = [[[0.0] * 3 for _ in range(width)] for _ in range(height)]
        cells = []
        for j in range(height - 1):
            for i in range(width if closed else width - 1):
                k = (i + 1) % width
                corners = [(j, i), (j, k), (j + 1, k), (j + 1, i)]
                a, b, c, d = (rows[y][x] for y, x in corners)
                n = cross(sub(c, a), sub(d, b))
                if flip:
                    n = [-x for x in n]
                    corners.reverse()
                for y, x in corners:
                    normals[y][x] = [p + q for p, q in zip(normals[y][x], n)]
                cells.append((j, i, corners))
        used = {}
        for j, i, corners in cells:
            material = look(j, i) if callable(look) else look
            if material is None:
                continue
            where = name
            if isinstance(material, tuple):
                where, material = material
            positions, out_normals, indices = self.part(where, material)
            four = []
            for y, x in corners:
                key = (where, material, y, x)
                if key not in used:
                    used[key] = len(positions)
                    positions.append(rows[y][x])
                    out_normals.append(unit(normals[y][x]))
                four.append(used[key])
            a, b, c, d = four
            indices += [a, b, c, a, c, d]

    def block(self, centre, size, material, name="inside", radius=0.03, tilt=0.0):
        """A box with round edges, turned around X."""
        half = [s / 2 - radius for s in size]
        around, up, rows = 16, 6, []
        for j in range(up + 1):
            lat = math.pi * (j / up - 0.5)
            row = []
            for i in range(around):
                lon = 2 * math.pi * (i + 0.5) / around
                d = [math.cos(lat) * math.cos(lon), math.sin(lat), -math.cos(lat) * math.sin(lon)]
                p = [math.copysign(h, x) + radius * x if abs(x) > 1e-9 else radius * x for h, x in zip(half, d)]
                if j in (0, up):
                    p = [math.copysign(half[0], math.cos(lon)), d[1] * radius + math.copysign(half[1], d[1]),
                         math.copysign(half[2], -math.sin(lon))]
                y, z = p[1], p[2]
                p[1] = y * math.cos(tilt) - z * math.sin(tilt)
                p[2] = y * math.sin(tilt) + z * math.cos(tilt)
                row.append([a + b for a, b in zip(p, centre)])
            rows.append(row)
        self.grid(rows, material, name, closed=True)
        for row, flip in ((rows[0], True), (rows[-1], False)):
            corners = [row[2], row[6], row[10], row[14]]
            self.grid([[corners[0], corners[1]], [corners[3], corners[2]]], material, name, flip=flip)

    def spin(self, profile, centre, material, name="wheels", side=1, around=28):
        """Turns (radius, x) pairs around an axis along X."""
        rows = []
        for radius, x in profile:
            rows.append([[centre[0] + side * x, centre[1] + radius * math.cos(a), centre[2] + radius * math.sin(a)]
                         for a in (2 * math.pi * i / around for i in range(around))])
        self.grid(rows, material, name, closed=True, flip=side > 0)

    def dish(self, profile, centre, material, name="headlights", around=32):
        """Turns (radius, z) pairs around an axis along Z, seen from the front."""
        rows = []
        for radius, z in profile:
            rows.append([[centre[0] + radius * math.cos(a), centre[1] + radius * math.sin(a), centre[2] + z]
                         for a in (2 * math.pi * i / around for i in range(around))])
        self.grid(rows, material, name, closed=True)

    def ring(self, centre, radius, tube, tilt, material, name="inside"):
        rows = []
        for j in range(9):
            b = 2 * math.pi * j / 8
            row = []
            for i in range(28):
                a = 2 * math.pi * i / 28
                r = radius + tube * math.cos(b)
                x, y, z = r * math.cos(a), r * math.sin(a), tube * math.sin(b)
                row.append([centre[0] + x, centre[1] + y * math.cos(tilt) - z * math.sin(tilt),
                            centre[2] + y * math.sin(tilt) + z * math.cos(tilt)])
            rows.append(row)
        self.grid(rows, material, name, closed=True, flip=True)


def outline(front, rear, half, corner_front, corner_rear, bow_front, bow_rear, counts):
    """Around the car as seen from above: front, left corner, left side, and so on. counts is how
    many steps each of these five takes: front, front corner, side, rear corner, rear. The sides
    are lists of z, so that windows and wheels get edges where they need them."""
    ahead, corner, sides, corner_back, back = counts
    points = []
    cf, cr = corner_front, corner_rear
    right = []
    # The right half, from the middle of the front to the middle of the rear.
    for i in range(ahead):
        x = (half - cf) * i / ahead
        right.append((x, front - bow_front * (x / half) ** 2, "front"))
    edge = front - bow_front * ((half - cf) / half) ** 2
    for i in range(corner):
        a = math.pi / 2 * i / corner
        right.append((half - cf + cf * math.sin(a), edge - cf * (1 - math.cos(a)), "front corner"))
    top, bottom = edge - cf, rear + bow_rear * ((half - cr) / half) ** 2 + cr
    for t, label in sides:
        right.append((half, mix(top, bottom, t), label))
    for i in range(corner_back):
        a = math.pi / 2 * i / corner_back
        right.append((half - cr + cr * math.cos(a), bottom - cr * math.sin(a), "rear corner"))
    for i in range(back + 1):
        x = (half - cr) * (1 - i / back)
        right.append((x, rear + bow_rear * (x / half) ** 2, "rear"))
    points = right + [(-x, z, label) for x, z, label in reversed(right[1:-1])]
    # A cell takes the label of the point where it starts; on the left that is its far end.
    labels = [p[2] for p in right[:-1]]
    labels += labels[::-1]
    return [(x, z) for x, z, _ in points], labels


def deck_height(z):
    return curve([(-2.15, 0.93), (-1.7, 0.97), (0.9, 0.94), (1.5, 0.88), (2.15, 0.73)], z)


def make_car(paint):
    car = Car()
    # The lower body. Steps along the side are close together at the wheels and doors.
    steps = [(i / 72, "side") for i in range(72)]
    loop, labels = outline(LENGTH / 2, -LENGTH / 2, WIDTH / 2, 0.42, 0.30, 0.16, 0.08, (10, 12, steps, 10, 8))
    count = len(loop)

    def low(x, z):
        floor = curve([(-2.15, 0.34), (-1.6, 0.21), (1.6, 0.19), (2.15, 0.24)], z)
        if abs(x) > WIDTH / 2 - 0.1:
            for axle in AXLES:
                reach = (WHEEL + 0.065) ** 2 - (z - axle) ** 2
                if reach > 0:
                    floor = max(floor, WHEEL + math.sqrt(reach))
        return floor

    # How far the side leans in, from the bottom up, and then the round shoulder.
    lean = [(0.0, 0.05), (0.14, 0.012), (0.3, 0.0), (0.62, 0.0), (1.0, 0.035)]
    levels = [0, 0.05, 0.12, 0.13, 0.2, 0.28, 0.36, 0.44, 0.52, 0.56, 0.62, 0.68, 0.74, 0.80, 0.84, 0.90, 0.95, 1.0]
    rows = []
    for t in levels:
        row = []
        for x, z in loop:
            inset = curve(lean, t)
            scale_x, scale_z = 1 - inset / (WIDTH / 2), 1 - inset * 1.6 / (LENGTH / 2)
            row.append([x * scale_x, mix(low(x, z), deck_height(z) - 0.06, t), z * scale_z])
        rows.append(row)
    for i in range(1, 6):
        a = math.pi / 2 * i / 5
        inset = 0.035 + 0.08 * (1 - math.cos(a))
        rows.append([[x * (1 - inset / (WIDTH / 2)), deck_height(z) - 0.06 + 0.06 * math.sin(a),
                      z * (1 - inset * 1.6 / (LENGTH / 2))] for x, z in loop])

    def look(j, i):
        t = levels[j] if j < len(levels) else 1.0
        x, z = ((a + b) / 2 for a, b in zip(loop[i], loop[(i + 1) % count]))
        label = labels[i]
        if t < 0.12:
            return "plastic"
        if t == 0.12 and label != "side":
            return "plastic"
        if label == "front" or (label == "front corner" and z > 1.72):
            if 0.56 <= t < 0.95 and abs(x) > 0.46:
                return ("left headlight" if x > 0 else "right headlight", "cover")
            if 0.2 <= t < 0.44 and abs(x) < 0.5:
                return "plastic"
            if 0.62 <= t < 0.80 and abs(x) < 0.46:
                return "plastic"
        if (label == "rear" and abs(x) > 0.46 or label == "rear corner") and 0.68 <= t < 0.90:
            return "tail lamp" if 0.74 <= t < 0.84 else "tail lens"
        if label == "side" and t < 1.0 and 0.13 <= t:
            for door in (0.88, -0.10, -0.98):
                if abs(z - door) < 0.026:
                    return "gap"
        return "paint"

    car.grid(rows, look, closed=True)

    # Behind the glass of each headlight: a dark box, and two reflectors with a bulb each.
    lamp_rows = [j for j, t in enumerate(levels) if 0.56 <= t <= 0.95]
    cells = [i for i in range(count // 2) if look(lamp_rows[0], i) == ("left headlight", "cover")]
    columns = list(range(cells[0], cells[-1] + 2))
    for side in (1, -1):
        box = []
        for j in [lamp_rows[0], *lamp_rows, lamp_rows[-1]]:
            row = []
            for i in [columns[0], *columns, columns[-1]]:
                x, y, z = rows[j][i]
                row.append([side * x, y, z])
            box.append(row)
        for j in range(1, len(box) - 1):
            for i in range(1, len(box[0]) - 1):
                box[j][i][2] -= 0.13
        car.grid(box, "housing", "headlights", flip=side < 0)
        for x, z, radius, bulb in ((0.56, 2.035, 0.068, "high beam"), (0.715, 1.965, 0.072, "headlamp")):
            centre = [side * x, 0.575, z]
            bowl = [(1.08, -0.1), (1.08, 0.06), (1.0, 0.08), (0.94, 0.0), (0.8, -0.3), (0.6, -0.52), (0.36, -0.66)]
            car.dish([(r * radius, d * radius) for r, d in bowl], centre, "chrome")
            lens = [(0.44, -0.66), (0.44, -0.3), (0.38, -0.14), (0.26, -0.04), (0.13, 0.0), (0.001, 0.01)]
            car.dish([(r * radius, d * radius) for r, d in lens], centre, bulb)

    # Bonnet and boot lid: from one shoulder to the other.
    half = count // 2
    edge = rows[-1]

    def lid(start, end):
        strips = []
        for i in range(start, end + 1):
            a, b = edge[i], edge[-i % count]
            strips.append([[mix(a[0], b[0], k / 12), a[1] + 0.035 * min(abs(a[0] - b[0]) / 1.5, 1) * (1 - (2 * k / 12 - 1) ** 2), a[2]]
                           for k in range(13)])
        car.grid(strips, "paint")

    zs = [p[1] for p in loop[:half + 1]]
    lid(0, min(i for i in range(half) if zs[i] < 0.90))
    lid(max(i for i in range(half) if zs[i] > -1.62), half)

    # Everything above: glass and what holds it.
    marks = [0, 0.03, 0.05, 0.12, 0.2, 0.3, 0.40, 0.445, 0.455, 0.49, 0.50, 0.6, 0.7, 0.8, 0.86, 0.90, 0.95]
    windows = [(t, "side") for t in marks]
    bottom, labels_up = outline(0.98, -1.70, 0.775, 0.09, 0.18, 0.16, 0.06, (8, 5, windows, 5, 8))
    top, _ = outline(0.16, -1.05, 0.56, 0.07, 0.14, 0.10, 0.04, (8, 5, windows, 5, 8))
    heights = [0, 0.05, 0.08, 0.2, 0.35, 0.5, 0.65, 0.8, 0.9, 0.95, 1.0]
    n = len(bottom)
    rows = []
    for t in heights:
        row = []
        for (x0, z0), (x1, z1) in zip(bottom, top):
            bulge = 0.045 * math.sin(math.pi * t)
            x, z = mix(x0, x1, t), mix(z0, z1, t)
            row.append([x * (1 + bulge), mix(deck_height(z0) - 0.01, 1.37, t), z + bulge * (0.5 if z > -0.4 else -0.5)])
        rows.append(row)
    side_cells = len(marks)
    first_side = 8 + 5

    def see(j, i):
        label = labels_up[i]
        framed = heights[j] < 0.08 or heights[j] >= 0.9
        if label == "front":
            return "trim" if framed else ("windscreen", "glass")
        if label == "rear":
            return "trim" if framed else ("rear window", "glass")
        if label in ("front corner", "rear corner"):
            return "paint"
        k = i - first_side if i < n // 2 else n - 1 - i - first_side
        t = marks[k] if 0 <= k < side_cells else 1
        if framed:
            return "trim" if heights[j] < 0.08 else "paint"
        if t < 0.03 or t >= 0.90:
            return "paint"
        if 0.445 <= t < 0.50:
            return "trim"
        which = "front" if t < 0.445 else "back"
        return (f"{'left' if i < n // 2 else 'right'} {which} window", "glass")

    car.grid(rows, see, closed=True)
    rim = rows[-1]
    strips = []
    for i in range(0, n // 2 + 1):
        a, b = rim[i], rim[-i % n]
        along = math.sin(math.pi * i / (n // 2)) ** 0.5
        strips.append([[mix(a[0], b[0], k / 12), a[1] + 0.05 * along * (1 - (2 * k / 12 - 1) ** 2), a[2]] for k in range(13)])
    car.grid(strips, "paint")

    # Wheels: tyre, rim and spokes, and a dark space around them.
    tyre = [(0.215, 0.10), (0.27, 0.112), (0.315, 0.10), (0.33, 0.07), (0.33, -0.07), (0.315, -0.10), (0.215, -0.11)]
    metal = [(0.215, 0.10), (0.205, 0.095), (0.195, 0.05), (0.19, -0.05)]
    for z in AXLES:
        for side in (1, -1):
            centre = [side * (WIDTH / 2 - 0.125), WHEEL, z]
            car.spin(tyre, centre, "rubber", side=side)
            car.spin(metal, centre, "metal", side=side)
            car.spin([(0.19, -0.02), (0.0001, -0.02)], centre, "gap", side=side)
            car.spin([(0.055, 0.02), (0.05, 0.075), (0.0001, 0.08)], centre, "metal", side=side, around=16)
            for k in range(5):
                a = 2 * math.pi * k / 5 + 0.3
                across = [-math.sin(a), math.cos(a)]
                lines = []
                for w, x in ((-1, 0.02), (-1, 0.062), (-0.6, 0.075), (0.6, 0.075), (1, 0.062), (1, 0.02)):
                    line = []
                    for r, wide, out in ((0.03, 0.03, 0.0), (0.12, 0.024, 0.004), (0.2, 0.034, 0.012)):
                        line.append([centre[0] + side * (x + out), centre[1] + r * math.cos(a) + w * wide * across[0],
                                     centre[2] + r * math.sin(a) + w * wide * across[1]])
                    lines.append(line)
                car.grid(lines, "metal", "wheels", flip=side < 0)
            arch = []
            for x in (WIDTH / 2 - 0.006, WIDTH / 2 - 0.34):
                arch.append([[side * x, WHEEL + 0.385 * math.sin(a), z + 0.385 * math.cos(a)]
                             for a in (math.pi * (0.9 * i / 20 + 0.05) for i in range(21))])
            car.grid(arch, "gap", "wheels", flip=side < 0)
            car.spin([(0.30, -0.215), (0.0001, -0.215)], centre, "gap", side=side)

    # Inside.
    car.block([0, 0.27, -0.35], [1.50, 0.10, 2.9], "gap")
    car.block([0, 0.80, 0.68], [1.40, 0.20, 0.34], "dash", radius=0.07)
    car.block([0, 0.6, 0.86], [1.5, 0.5, 0.2], "gap")
    car.block([0, 0.91, -1.50], [1.36, 0.05, 0.42], "dash", radius=0.02)
    for x in (0.36, -0.36):
        car.block([x, 0.50, 0.02], [0.50, 0.18, 0.52], "seat", radius=0.07)
        car.block([x, 0.83, -0.31], [0.48, 0.60, 0.15], "seat", radius=0.07, tilt=-0.22)
        car.block([x, 1.19, -0.41], [0.25, 0.17, 0.10], "seat", radius=0.045, tilt=-0.15)
    car.block([0, 0.50, -0.86], [1.26, 0.18, 0.50], "seat", radius=0.07)
    car.block([0, 0.82, -1.20], [1.26, 0.56, 0.15], "seat", radius=0.07, tilt=-0.3)
    for x in (0.36, -0.36):
        car.block([x, 1.12, -1.31], [0.24, 0.14, 0.09], "seat", radius=0.04, tilt=-0.25)
    car.ring([0.36, 0.93, 0.42], 0.175, 0.016, 0.45, "gap")
    car.block([0.36, 0.93, 0.43], [0.33, 0.05, 0.03], "gap", radius=0.014, tilt=0.45)
    car.block([0, 1.27, 0.28], [0.22, 0.06, 0.03], "gap", radius=0.014)

    # Mirrors, handles and number plates.
    for side in (1, -1):
        car.block([side * 0.93, 0.99, 0.62], [0.20, 0.13, 0.11], "paint", "details", 0.05)
        car.block([side * 0.82, 0.945, 0.62], [0.12, 0.03, 0.05], "trim", "details", 0.014)
        for z in (0.06, -0.82):
            car.block([side * (WIDTH / 2 - 0.004), 0.775, z], [0.03, 0.026, 0.17], "trim", "details", 0.012)
    car.block([0, 0.43, LENGTH / 2 + 0.006], [0.50, 0.11, 0.05], "plate", "details", 0.008)
    car.block([0, 0.60, -LENGTH / 2 - 0.002], [0.50, 0.11, 0.03], "plate", "details", 0.008)
    return car.parts, paint


def linear(color):
    values = [int(color[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    return [round(v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4, 5) for v in values]


def material(name, paint):
    looks = {
        # colour, roughness, metalness
        "paint": (paint, 0.28, 0.0),
        "trim": ("#14161a", 0.45, 0.0),
        "plastic": ("#1b1d20", 0.7, 0.0),
        "gap": ("#08090a", 0.9, 0.0),
        "rubber": ("#121314", 0.85, 0.0),
        "metal": ("#c3c7cb", 0.3, 1.0),
        "dash": ("#24262a", 0.8, 0.0),
        "seat": ("#5b4f45", 0.85, 0.0),
        "plate": ("#e8e4d2", 0.5, 0.0),
        "headlamp": ("#ffffff", 0.2, 0.0),
        "high beam": ("#dfe6ea", 0.08, 0.0),
        "chrome": ("#e6e9ec", 0.12, 1.0),
        "housing": ("#101215", 0.5, 0.0),
        "tail lamp": ("#a01010", 0.2, 0.0),
        "tail lens": ("#5c0a0a", 0.12, 0.0),
        "glass": ("#0c1416", 0.04, 0.0),
        "cover": ("#0b0e10", 0.03, 0.0),
    }
    color, roughness, metalness = looks[name]
    opacity = {"glass": 0.34, "cover": 0.1}.get(name, 1)
    made = {
        "name": name,
        "doubleSided": name in ("paint", "trim", "glass", "gap", "chrome", "housing"),
        "pbrMetallicRoughness": {
            "baseColorFactor": linear(color) + [opacity],
            "roughnessFactor": roughness,
            "metallicFactor": metalness,
        },
    }
    if opacity < 1:
        made["alphaMode"] = "BLEND"
    if name == "headlamp":
        made["emissiveFactor"] = linear("#fff1d6")
        made["extensions"] = {"KHR_materials_emissive_strength": {"emissiveStrength": 40}}
    if name == "tail lamp":
        made["emissiveFactor"] = linear("#ff2010")
        made["extensions"] = {"KHR_materials_emissive_strength": {"emissiveStrength": 1.5}}
    return made


def write_glb(path, parts, paint):
    data, views, accessors, materials, names, meshes, nodes = bytearray(), [], [], [], [], [], []

    def add(values, kind, form, target, **more):
        while len(data) % 4:
            data.append(0)
        start = len(data)
        data.extend(struct.pack(f"<{len(values)}{form}", *values))
        views.append({"buffer": 0, "byteOffset": start, "byteLength": len(data) - start, "target": target})
        size = 3 if kind == "VEC3" else 1
        number = 5126 if form == "f" else 5123
        accessors.append({"bufferView": len(views) - 1, "componentType": number, "count": len(values) // size, "type": kind, **more})
        return len(accessors) - 1

    for (name, look), (positions, normals, indices) in parts.items():
        if look not in names:
            names.append(look)
            materials.append(material(look, paint))
        # Around its own middle, so that panes of glass are drawn in the right order.
        lowest, highest = ([f(p[k] for p in positions) for k in range(3)] for f in (min, max))
        middle = [round((a + b) / 2, 4) for a, b in zip(lowest, highest)]
        flat = [round(p[k] - middle[k], 4) for p in positions for k in range(3)]
        bounds = [[f(flat[k::3]) for k in range(3)] for f in (min, max)]
        attributes = {
            "POSITION": add(flat, "VEC3", "f", 34962, min=bounds[0], max=bounds[1]),
            "NORMAL": add([x for n in normals for x in n], "VEC3", "f", 34962),
        }
        corners = add(indices, "SCALAR", "H", 34963)
        meshes.append({"primitives": [{"attributes": attributes, "indices": corners, "material": names.index(look)}]})
        node = name if look in ("glass", "cover") else f"{name} {look}"
        nodes.append({"name": node, "mesh": len(meshes) - 1, "translation": middle})
    while len(data) % 4:
        data.append(0)
    document = {
        "asset": {"version": "2.0", "generator": "scripts/make-car.py"},
        "extensionsUsed": ["KHR_materials_emissive_strength"],
        "scene": 0, "scenes": [{"nodes": list(range(len(nodes)))}], "nodes": nodes, "meshes": meshes,
        "materials": materials, "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(data)}],
    }
    text = json.dumps(document, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    with open(path, "wb") as file:
        file.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(data)))
        file.write(struct.pack("<I4s", len(text), b"JSON") + text)
        file.write(struct.pack("<I4s", len(data), b"BIN\0") + data)


if __name__ == "__main__":
    for color, name in (("#1f5f8b", "car-blue"), ("#8f1f1c", "car-red")):
        write_glb(f"{sys.argv[1]}/{name}.glb", *make_car(color))
