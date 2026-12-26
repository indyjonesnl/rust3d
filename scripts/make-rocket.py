#!/usr/bin/env python3
"""Writes examples/scenes/models/rocket.glb, the model in the gallery.

It has a bit of everything that glTF files contain: a hierarchy, meshes that are
used more than once, and a texture for every property of a surface.
"""
import json, math, struct, sys, zlib

W, H = 256, 512  # Texture size. Across is around the hull, down is from tip to tail.
CREAM, RED, DARK = (236, 230, 214), (196, 44, 36), (52, 56, 66)


def png(pixel):
    rows = b"".join(
        b"\0" + b"".join(bytes(pixel(x, y)) for x in range(W)) for y in range(H)
    )
    chunk = lambda kind, data: (
        struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    )
    header = struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def window(x, y):
    """Distance to the nearest of four round windows, in window radii."""
    dx = (x + W / 8) % (W / 4) - W / 8
    # The hull is about 3.1 around and 4 long, so texels are not square.
    return math.hypot(dx * 3.1 / W, (y - 190) * 4 / H) / 0.17


def color(x, y):
    if window(x, y) < 1.35:
        return DARK
    if y < 112 or y > 470:
        return RED
    if 300 <= y < 364:
        return RED if (x // 32 + (y - 300) // 32) % 2 else CREAM
    return CREAM


def rough_metal(x, y):
    # Green is roughness, blue is metalness.
    rim = 1 <= window(x, y) < 1.35
    return (0, 90 if rim else 130, 255 if rim else 0)


def bumps(x, y):
    d = window(x, y)
    nx = ny = 0.0
    if d >= 1.35:
        for value, axis in ((x, 0), (y, 1)):
            offset = (value + 32) % 64 - 32
            if abs(offset) <= 2:
                # The near side of a groove faces its middle, and so does the far.
                slope = -0.6 * offset / 2
                nx, ny = (nx + slope, ny) if axis == 0 else (nx, ny - slope)
    nz = 1 / math.sqrt(1 + nx * nx + ny * ny)
    return tuple(round((c * nz * 0.5 + 0.5) * 255) for c in (nx, ny, 1))


def glow(x, y):
    return (255, 196, 90) if window(x, y) < 1 else (0, 0, 0)


def shade(x, y):
    # Darker where the fins meet the hull.
    return (round(255 * (1 - 0.6 * max(0, (y - 400) / 112))),) * 3


def lathe(profile, sides):
    """Turns (radius, height) points, from top to bottom, around the Y axis."""
    p, n, t, i = [], [], [], []
    for row, (r, y) in enumerate(profile):
        before, after = profile[max(row - 1, 0)], profile[min(row + 1, len(profile) - 1)]
        dr, dy = after[0] - before[0], after[1] - before[1]
        length = math.hypot(dr, dy)
        for s in range(sides + 1):
            a = 2 * math.pi * s / sides
            p.append((r * math.sin(a), y, r * math.cos(a)))
            n.append((-dy / length * math.sin(a), dr / length, -dy / length * math.cos(a)))
            t.append((s / sides, (profile[0][1] - y) / (profile[0][1] - profile[-1][1])))
    for row in range(len(profile) - 1):
        for s in range(sides):
            a, b = row * (sides + 1) + s, (row + 1) * (sides + 1) + s
            i += [a, b, b + 1, a, b + 1, a + 1]
    return p, n, t, i


def fin():
    """A swept plate in the XY plane without normals, so its faces are flat."""
    outline = [(0.3, 0.9), (0.95, 0.1), (0.95, -0.45), (0.3, 0.05)]
    p = [(x, y, z) for z in (0.05, -0.05) for x, y in outline]
    i = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7]
    for a in range(4):
        b = (a + 1) % 4
        i += [a, b, b + 4, a, b + 4, a + 4]
    return p, None, None, i


binary, views, accessors = bytearray(), [], []


def view(data):
    binary.extend(b"\0" * (-len(binary) % 4))
    views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)})
    binary.extend(data)
    return len(views) - 1


def accessor(values, kind):
    if kind == "SCALAR":
        data, component = struct.pack(f"<{len(values)}H", *values), 5123
    else:
        data, component = b"".join(struct.pack(f"<{len(v)}f", *v) for v in values), 5126
    accessors.append({"bufferView": view(data), "componentType": component,
                      "count": len(values), "type": kind})
    return len(accessors) - 1


def mesh(name, shape, material):
    p, n, t, i = shape
    attributes = {"POSITION": accessor(p, "VEC3")}
    single = [struct.unpack("<3f", struct.pack("<3f", *v)) for v in p]
    accessors[-1]["min"] = [min(c) for c in zip(*single)]
    accessors[-1]["max"] = [max(c) for c in zip(*single)]
    if n:
        attributes["NORMAL"] = accessor(n, "VEC3")
        attributes["TEXCOORD_0"] = accessor(t, "VEC2")
    primitive = {"attributes": attributes, "indices": accessor(i, "SCALAR"), "material": material}
    return {"name": name, "primitives": [primitive]}


hull = [(0.5 * math.sin(math.pi * min(1, k / 20) / 2) ** 0.8, 4 - 1.5 * (1 - math.cos(math.pi * k / 40)))
        for k in range(21)] + [(0.5, 2.0), (0.5, 1.2), (0.47, 0.8), (0.4, 0.4), (0.34, 0.15), (0.3, 0.0)]
nozzle = [(0.18, 0.05), (0.2, -0.05), (0.26, -0.2), (0.34, -0.4)]
meshes = [mesh("hull", lathe(hull, 48), 0), mesh("fin", fin(), 1), mesh("nozzle", lathe(nozzle, 32), 2)]

names = {"color": color, "rough-metal": rough_metal, "bumps": bumps, "glow": glow, "shade": shade}
images = [{"name": n, "mimeType": "image/png", "bufferView": view(png(f))} for n, f in names.items()]


def turned(k):
    a = math.pi / 4 + k * math.pi / 2
    return [0, math.sin(a / 2), 0, math.cos(a / 2)]


fins = [{"name": f"fin {k + 1}", "mesh": 1, "rotation": turned(k)} for k in range(4)]
document = {
    "asset": {"version": "2.0", "generator": "rust3d scripts/make-rocket.py"},
    "scene": 0,
    "scenes": [{"nodes": [0]}],
    "nodes": [{"name": "rocket", "children": [1, 2, 3], "translation": [0, 0.45, 0]},
              {"name": "hull", "mesh": 0}, {"name": "nozzle", "mesh": 2},
              {"name": "fins", "children": [4, 5, 6, 7]}] + fins,
    "materials": [
        {"name": "paint",
         "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicRoughnessTexture": {"index": 1}},
         "normalTexture": {"index": 2}, "emissiveTexture": {"index": 3}, "emissiveFactor": [1, 1, 1],
         "occlusionTexture": {"index": 4}},
        {"name": "red", "pbrMetallicRoughness": {
            "baseColorFactor": [0.55, 0.025, 0.018, 1], "metallicFactor": 0, "roughnessFactor": 0.45}},
        {"name": "steel", "doubleSided": True, "pbrMetallicRoughness": {
            "baseColorFactor": [0.5, 0.52, 0.56, 1], "metallicFactor": 0.6, "roughnessFactor": 0.4}},
    ],
    "meshes": meshes,
    "textures": [{"source": k} for k in range(len(images))],
    "images": images,
    "accessors": accessors,
    "bufferViews": views,
    "buffers": [{"byteLength": len(binary)}],
}
text = json.dumps(document, separators=(",", ":")).encode()
text += b" " * (-len(text) % 4)
binary.extend(b"\0" * (-len(binary) % 4))
with open(sys.argv[1] if len(sys.argv) > 1 else "examples/scenes/models/rocket.glb", "wb") as out:
    out.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(binary)))
    out.write(struct.pack("<I4s", len(text), b"JSON") + text)
    out.write(struct.pack("<I4s", len(binary), b"BIN\0") + binary)
