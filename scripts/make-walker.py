#!/usr/bin/env python3
"""Writes examples/scenes/models/walker.glb: a figure with a skeleton that can walk and wave.

One mesh, whose vertices follow the joints of the skeleton: near a knee or an elbow
they follow two at once, so that it bends without a crease. It faces +Z.
"""
import json, math, struct, sys

# Joint: parent, position. The figure is made in this pose, with its arms down.
JOINTS = {
    "hips": (None, (0, 0.95, 0)),
    "chest": ("hips", (0, 1.15, 0)),
    "head": ("chest", (0, 1.5, 0)),
    "left arm": ("chest", (0.24, 1.42, 0)), "left forearm": ("left arm", (0.27, 1.13, 0)),
    "right arm": ("chest", (-0.24, 1.42, 0)), "right forearm": ("right arm", (-0.27, 1.13, 0)),
    "left leg": ("hips", (0.1, 0.9, 0)), "left shin": ("left leg", (0.1, 0.5, 0)),
    "left foot": ("left shin", (0.1, 0.1, 0)),
    "right leg": ("hips", (-0.1, 0.9, 0)), "right shin": ("right leg", (-0.1, 0.5, 0)),
    "right foot": ("right shin", (-0.1, 0.1, 0)),
}
NAMES = list(JOINTS)
SIDES = 20


class Part:
    """What has one material."""

    def __init__(self):
        self.p, self.n, self.joints, self.weights, self.i = [], [], [], [], []

    def tube(self, rings, follow):
        """Joins ellipses, given as (centre, x radius, z radius), from top to bottom."""
        first = len(self.p)
        for k, ((cx, y, cz), rx, rz) in enumerate(rings):
            (above, ax, _), (below, bx, _) = rings[max(k - 1, 0)], rings[min(k + 1, len(rings) - 1)]
            slope = (ax - bx) / ((below[1] - above[1]) or -1e-9)
            for s in range(SIDES):
                a = 2 * math.pi * s / SIDES
                self.p.append((cx + rx * math.sin(a), y, cz + rz * math.cos(a)))
                n = (math.sin(a) / max(rx, 1e-4), slope / max(rx, 1e-4), math.cos(a) / max(rz, 1e-4))
                length = math.hypot(*n)
                self.n.append(tuple(c / length for c in n))
                pairs = follow(y) + [(0, 0)] * 4
                self.joints.append([j for j, _ in pairs[:4]])
                self.weights.append([w for _, w in pairs[:4]])
        for k in range(len(rings) - 1):
            for s in range(SIDES):
                a, b = first + k * SIDES + s, first + k * SIDES + (s + 1) % SIDES
                self.i += [a, a + SIDES, b + SIDES, a, b + SIDES, b]


def blend(*chain, reach=0.07):
    """Follows joints from top to bottom, changing over gradually where each begins."""
    def follow(y):
        shares, rest = [], 1.0
        for name in reversed(chain[1:]):
            t = min(1, max(0, (JOINTS[name][1][1] + reach - y) / (2 * reach)))
            shares.append((NAMES.index(name), rest * t))
            rest *= 1 - t
        shares.append((NAMES.index(chain[0]), rest))
        return [(j, w) for j, w in shares if w > 0]
    return follow


def smooth(knots, steps):
    """More rings between (y, radius x, radius z, centre x, centre z), rounded by cosines."""
    rings = []
    for a, b in zip(knots, knots[1:]):
        for k in range(steps):
            t = (1 - math.cos(math.pi * k / steps)) / 2
            y, rx, rz, x, z = (u + (v - u) * t for u, v in zip(a, b))
            rings.append(((x, y, z), rx, rz))
    y, rx, rz, x, z = knots[-1]
    return rings + [((x, y, z), rx, rz)]


def dome(y, rx, rz, x, z, height):
    """A rounded end: above y, or below it if the height is negative."""
    rings = []
    for k in range(6):
        a = math.pi / 2 * k / 6
        rings.append(((x, y + height * math.cos(a), z), max(rx * math.sin(a), 1e-4), max(rz * math.sin(a), 1e-4)))
    return rings if height > 0 else rings[::-1]


def ball(x, y, z, r):
    return [((x, y + r * math.cos(math.pi * k / 12), z), max(r * math.sin(math.pi * k / 12), 1e-4),
             max(r * math.sin(math.pi * k / 12), 1e-4)) for k in range(13)]


skin, shirt, trousers, dark = Part(), Part(), Part(), Part()
skin.tube(ball(0, 1.68, 0, 0.17), blend("head"))
skin.tube(smooth([(1.6, 0.065, 0.065, 0, 0), (1.44, 0.075, 0.075, 0, 0)], 3), blend("head", reach=0.03))
for x in (-0.065, 0.065):
    dark.tube(ball(x, 1.71, 0.15, 0.026), blend("head"))
shirt.tube(dome(1.4, 0.21, 0.12, 0, 0, 0.1)
           + smooth([(1.4, 0.21, 0.12, 0, 0), (1.15, 0.18, 0.125, 0, 0), (0.9, 0.205, 0.145, 0, 0)], 6)
           + dome(0.9, 0.205, 0.145, 0, 0, -0.02),
           lambda y: blend("chest", "hips", reach=0.1)(y - 0.1))
for side, name in ((1, "left"), (-1, "right")):
    x = 0.24 * side
    arm = blend(f"{name} arm", f"{name} forearm")
    shirt.tube(dome(1.41, 0.07, 0.07, x, 0, 0.065) + smooth([(1.41, 0.07, 0.07, x, 0), (1.28, 0.062, 0.062, x + 0.015 * side, 0),
                       (1.13, 0.055, 0.055, x + 0.03 * side, 0), (0.98, 0.05, 0.05, x + 0.035 * side, 0)], 6), arm)
    skin.tube(smooth([(1.0, 0.038, 0.038, x + 0.035 * side, 0), (0.92, 0.036, 0.04, x + 0.035 * side, 0),
                      (0.86, 0.042, 0.05, x + 0.035 * side, 0.01)], 4)
              + dome(0.86, 0.042, 0.05, x + 0.035 * side, 0.01, -0.055), arm)
    x = 0.1 * side
    leg = blend("hips", f"{name} leg", f"{name} shin", f"{name} foot", reach=0.06)
    trousers.tube(smooth([(1.0, 0.06, 0.09, x * 0.8, 0), (0.88, 0.092, 0.115, x, 0), (0.7, 0.08, 0.09, x, 0),
                          (0.5, 0.066, 0.07, x, 0), (0.3, 0.06, 0.064, x, 0), (0.12, 0.058, 0.06, x, 0)], 6), leg)
    dark.tube(smooth([(0.15, 0.045, 0.045, x, 0), (0.09, 0.058, 0.08, x, 0.02), (0.05, 0.065, 0.13, x, 0.05),
                      (0.0, 0.062, 0.13, x, 0.05), (-0.0005, 0.001, 0.001, x, 0.05)], 4), blend(f"{name} foot"))


def turn(x=0.0, z=0.0):
    """A rotation about X, then Z, in degrees."""
    x, z = math.radians(x) / 2, math.radians(z) / 2
    return (math.sin(x) * math.cos(z), math.sin(x) * math.sin(z), math.cos(x) * math.sin(z), math.cos(x) * math.cos(z))


STEPS = 16


def cycle(pose):
    return [pose(2 * math.pi * k / STEPS) for k in range(STEPS + 1)]


def walk():
    for side, name in ((0, "left"), (math.pi, "right")):
        yield f"{name} leg", "rotation", cycle(lambda a: turn(-28 * math.sin(a + side)))
        # The knee bends while the leg swings forward.
        yield f"{name} shin", "rotation", cycle(lambda a: turn(6 + 48 * max(0, math.cos(a + side)) ** 2))
        yield f"{name} foot", "rotation", cycle(lambda a: turn(-8 * math.sin(a + side) + 4))
        yield f"{name} arm", "rotation", cycle(lambda a: turn(26 * math.sin(a + side), 4 if side == 0 else -4))
        yield f"{name} forearm", "rotation", cycle(lambda a: turn(-22 + 12 * math.sin(a + side)))
    yield "hips", "translation", cycle(lambda a: (0, 0.93 + 0.022 * math.cos(2 * a), 0))
    yield "chest", "rotation", cycle(lambda a: turn(4, 2 * math.sin(a)))


def wave():
    yield "right arm", "rotation", cycle(lambda a: turn(0, -140 + 5 * math.sin(a)))
    yield "right forearm", "rotation", cycle(lambda a: turn(0, -28 + 26 * math.sin(2 * a)))
    yield "left arm", "rotation", cycle(lambda a: turn(0, 7 + 2 * math.sin(a)))
    yield "head", "rotation", cycle(lambda a: turn(0, 7 * math.sin(a)))
    yield "chest", "rotation", cycle(lambda a: turn(0, 2 * math.sin(a)))


binary, views, accessors = bytearray(), [], []


def accessor(values, kind, component, letter, **extra):
    rows = [v if hasattr(v, "__len__") else (v,) for v in values]
    data = b"".join(struct.pack(f"<{len(v)}{letter}", *v) for v in rows)
    binary.extend(b"\0" * (-len(binary) % 4))
    views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)})
    binary.extend(data)
    if extra.pop("bounds", False):
        single = [struct.unpack(f"<{len(v)}f", struct.pack(f"<{len(v)}f", *v)) for v in rows]
        extra = {"min": [min(c) for c in zip(*single)], "max": [max(c) for c in zip(*single)]}
    accessors.append({"bufferView": len(views) - 1, "componentType": component, "count": len(rows), "type": kind, **extra})
    return len(accessors) - 1


def primitive(part, material):
    return {"material": material, "indices": accessor(part.i, "SCALAR", 5123, "H"), "attributes": {
        "POSITION": accessor(part.p, "VEC3", 5126, "f", bounds=True), "NORMAL": accessor(part.n, "VEC3", 5126, "f"),
        "JOINTS_0": accessor(part.joints, "VEC4", 5121, "B"), "WEIGHTS_0": accessor(part.weights, "VEC4", 5126, "f")}}


def animation(name, duration, tracks):
    times = accessor([duration * k / STEPS for k in range(STEPS + 1)], "SCALAR", 5126, "f", bounds=True)
    samplers, channels = [], []
    for joint, path, values in tracks:
        channels.append({"sampler": len(samplers), "target": {"node": NAMES.index(joint), "path": path}})
        samplers.append({"input": times, "output": accessor(values, "VEC4" if path == "rotation" else "VEC3", 5126, "f")})
    return {"name": name, "samplers": samplers, "channels": channels}


nodes = []
for name, (parent, position) in JOINTS.items():
    base = JOINTS[parent][1] if parent else (0, 0, 0)
    node = {"name": name, "translation": [round(a - b, 6) for a, b in zip(position, base)]}
    children = [NAMES.index(other) for other, (p, _) in JOINTS.items() if p == name]
    nodes.append({**node, "children": children} if children else node)
nodes.append({"name": "body", "mesh": 0, "skin": 0})
nodes.append({"name": "walker", "children": [0, len(nodes) - 1]})

inverses = [(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -x, -y, -z, 1) for _, (x, y, z) in JOINTS.values()]
paint = lambda name, color, roughness: {"name": name, "pbrMetallicRoughness": {
    "baseColorFactor": [*color, 1], "metallicFactor": 0, "roughnessFactor": roughness}}
document = {
    "asset": {"version": "2.0", "generator": "rust3d scripts/make-walker.py"},
    "scene": 0,
    "scenes": [{"nodes": [len(nodes) - 1]}],
    "nodes": nodes,
    "materials": [paint("skin", (0.72, 0.38, 0.22), 0.6), paint("shirt", (0.78, 0.13, 0.06), 0.8),
                  paint("trousers", (0.05, 0.12, 0.28), 0.85), paint("dark", (0.03, 0.025, 0.025), 0.4)],
    "meshes": [{"name": "body", "primitives": [primitive(p, m) for m, p in enumerate((skin, shirt, trousers, dark))]}],
    "skins": [{"name": "skeleton", "joints": list(range(len(NAMES))), "inverseBindMatrices": accessor(inverses, "MAT4", 5126, "f")}],
    "animations": [animation("walk", 1.0, walk()), animation("wave", 2.0, wave())],
    "accessors": accessors,
    "bufferViews": views,
    "buffers": [{"byteLength": 0}],
}
binary.extend(b"\0" * (-len(binary) % 4))
document["buffers"][0]["byteLength"] = len(binary)
text = json.dumps(document, separators=(",", ":")).encode()
text += b" " * (-len(text) % 4)
with open(sys.argv[1] if len(sys.argv) > 1 else "examples/scenes/models/walker.glb", "wb") as out:
    out.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(binary)))
    out.write(struct.pack("<I4s", len(text), b"JSON") + text)
    out.write(struct.pack("<I4s", len(binary), b"BIN\0") + binary)
