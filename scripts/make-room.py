#!/usr/bin/env python3
"""Makes examples/scenes/room.json and its light maps: a room with a lamp in the ceiling.

    python3 scripts/make-room.py

Follows light from the lamp to every surface and on to the others, and stores what arrives
in textures/room-*.png. Takes about a minute. Needs nothing but Python.
"""

import json
import math
import random
import struct
import zlib
from multiprocessing import Pool
from pathlib import Path

SCENES = Path(__file__).resolve().parent.parent / "examples" / "scenes"
# The room is 3 m wide, high and deep.
HALF = 1.5
LAMP = 0.45  # Half its width.
LAMP_LIGHT = (30.0, 25.0, 18.5)
# What the white of a light map stands for.
WHITE = 9.0
BOX = {"at": (0.55, 0.0, -0.5), "size": (0.8, 1.6, 0.8), "turn": 18.0}
BALL = {"at": (-0.6, 0.5, 0.45), "radius": 0.5}
RAYS = 220
BOUNCES = 3

GREY, RED, GREEN = "#d9d4ca", "#b3261c", "#3f8f3a"
BOX_COLOR, BALL_COLOR = "#d9d4ca", "#3f86b5"


def linear(color):
    codes = [int(color[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    return tuple(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in codes)


def srgb(c):
    c = min(max(c, 0.0), 1.0)
    return round(255 * (c * 12.92 if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055))


def add(a, b, scale=1.0):
    return (a[0] + b[0] * scale, a[1] + b[1] * scale, a[2] + b[2] * scale)


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    return add((0, 0, 0), a, 1 / math.sqrt(dot(a, a)))


SIN, COS = math.sin(math.radians(BOX["turn"])), math.cos(math.radians(BOX["turn"]))


def into_box(v):
    return (v[0] * COS - v[2] * SIN, v[1], v[0] * SIN + v[2] * COS)


def out_of_box(v):
    return (v[0] * COS + v[2] * SIN, v[1], -v[0] * SIN + v[2] * COS)


class Rectangle:
    """Texture coordinates run from `corner` along `right` and `up`."""

    def __init__(self, corner, right, up, color, size):
        self.corner, self.right, self.up = corner, right, up
        self.normal = unit(cross(right, up))
        self.color, self.size = linear(color), size

    def spot(self, u, v):
        return add(add(self.corner, self.right, u), self.up, v), self.normal

    def hit(self, start, towards):
        facing = dot(towards, self.normal)
        if facing > -1e-9:
            return None
        distance = dot(add(self.corner, start, -1), self.normal) / facing
        if distance < 1e-6:
            return None
        inside = add(add(start, towards, distance), self.corner, -1)
        u = dot(inside, self.right) / dot(self.right, self.right)
        v = dot(inside, self.up) / dot(self.up, self.up)
        return (distance, u, v) if 0 <= u <= 1 and 0 <= v <= 1 else None


class Ball:
    """Texture coordinates as those of rust3d's sphere: around from +Z over +X, and up."""

    def __init__(self, centre, radius, color, size):
        self.centre, self.radius, self.color, self.size = centre, radius, linear(color), size

    def spot(self, u, v):
        around, up = u * math.tau, (v - 0.5) * math.pi
        normal = (math.sin(around) * math.cos(up), math.sin(up), math.cos(around) * math.cos(up))
        return add(self.centre, normal, self.radius), normal

    def hit(self, start, towards):
        away = add(start, self.centre, -1)
        b = dot(away, towards)
        root = b * b - dot(away, away) + self.radius**2
        if root < 0 or -b - math.sqrt(root) < 1e-6:
            return None
        distance = -b - math.sqrt(root)
        n = add(away, towards, distance)
        u = (math.atan2(n[0], n[2]) / math.tau) % 1.0
        v = math.asin(max(-1.0, min(1.0, n[1] / self.radius))) / math.pi + 0.5
        return distance, u, v


def box_faces():
    """The box's sides and top, as rectangles."""
    (w, h, d), at = BOX["size"], BOX["at"]
    sides = [
        ((-w / 2, 0, d / 2), (w, 0, 0), (0, h, 0)),
        ((w / 2, 0, d / 2), (0, 0, -d), (0, h, 0)),
        ((w / 2, 0, -d / 2), (-w, 0, 0), (0, h, 0)),
        ((-w / 2, 0, -d / 2), (0, 0, d), (0, h, 0)),
        ((-w / 2, h, d / 2), (w, 0, 0), (0, 0, -d)),
    ]
    return [
        Rectangle(add(out_of_box(corner), at), out_of_box(right), out_of_box(up), BOX_COLOR, (24, 40))
        for corner, right, up in sides
    ]


S, H = 2 * HALF, HALF
WALLS = {
    "floor": Rectangle((-H, 0, H), (S, 0, 0), (0, 0, -S), GREY, (64, 64)),
    "ceiling": Rectangle((-H, S, -H), (S, 0, 0), (0, 0, S), GREY, (32, 32)),
    "back": Rectangle((-H, 0, -H), (S, 0, 0), (0, S, 0), GREY, (64, 64)),
    "left": Rectangle((-H, 0, H), (0, 0, -S), (0, S, 0), RED, (32, 32)),
    "right": Rectangle((H, 0, -H), (0, 0, S), (0, S, 0), GREEN, (32, 32)),
}
SURFACES = [*WALLS.values(), Ball(BALL["at"], BALL["radius"], BALL_COLOR, (64, 32)), *box_faces()]


def nearest(start, towards):
    best = None
    for index, surface in enumerate(SURFACES):
        hit = surface.hit(start, towards)
        if hit and (best is None or hit[0] < best[1][0]):
            best = index, hit
    return best


def from_lamp(at, normal, rng):
    """Light straight from the lamp, through a grid of points on it."""
    share, grid = 0.0, 7
    for i in range(grid):
        for j in range(grid):
            x, z = ((k + rng.random()) / grid * 2 - 1 for k in (i, j))
            away = add((x * LAMP, S - 0.01, z * LAMP), at, -1)
            distance = math.sqrt(dot(away, away))
            towards = add((0, 0, 0), away, 1 / distance)
            facing = dot(normal, towards)
            if facing <= 0 or towards[1] <= 0:
                continue
            blocked = nearest(at, towards)
            if blocked is None or blocked[1][0] > distance - 1e-4:
                share += facing * towards[1] / distance**2
    return add((0, 0, 0), LAMP_LIGHT, share * (2 * LAMP) ** 2 / grid**2)


def spots(index):
    surface = SURFACES[index]
    width, height = surface.size
    for y in range(height):
        for x in range(width):
            at, normal = surface.spot((x + 0.5) / width, (y + 0.5) / height)
            yield add(at, normal, 1e-4), normal


def first(index):
    rng = random.Random(index)
    return [from_lamp(at, normal, rng) for at, normal in spots(index)]


def look_up(light, u, v, size):
    x = min(int(u * size[0]), size[0] - 1)
    y = min(int(v * size[1]), size[1] - 1)
    return light[y * size[0] + x]


def bounce(job):
    """What one surface gets from all others, given the light on those."""
    index, lights = job
    rng, result = random.Random(index + 100), []
    for at, normal in spots(index):
        total = (0.0, 0.0, 0.0)
        for ray in range(RAYS):
            # Evenly spread, and more of them close to the normal.
            height = 1 - 2 * (ray + rng.random()) / RAYS
            around, radius = (ray * 0.618034 + rng.random() * 0.05) * math.tau, math.sqrt(1 - height**2)
            sphere = (radius * math.cos(around), height, radius * math.sin(around))
            towards = unit(add(normal, sphere, 0.9999))
            found = nearest(at, towards)
            if found:
                other, (_, u, v) = found
                surface = SURFACES[other]
                light = look_up(lights[other], u, v, surface.size)
                total = add(total, tuple(l * c for l, c in zip(light, surface.color)))
        result.append(add((0, 0, 0), total, 1 / RAYS))
    return result


def smooth(light, size, around):
    """Averages neighbours, to hide that rays are few."""
    (width, height), result = size, []
    for y in range(height):
        for x in range(width):
            total = (0.0, 0.0, 0.0)
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    column = (x + dx) % width if around else min(max(x + dx, 0), width - 1)
                    total = add(total, light[min(max(y + dy, 0), height - 1) * width + column], 1 / 9)
            result.append(total)
    return result


def save(name, light, size):
    """Writes a PNG. Rows start at the top there."""
    width, height = size
    rows = b""
    for y in reversed(range(height)):
        row = light[y * width : (y + 1) * width]
        rows += b"\0" + bytes(srgb(c / WHITE) for pixel in row for c in pixel)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
    (SCENES / "textures" / f"room-{name}.png").write_bytes(data)


def material(name, color, wrap="clamp", **more):
    light_map = {"image": f"textures/room-{name}.png", "wrap": wrap}
    return {"type": "standard", "color": color, **more, "light_map": light_map, "light_map_intensity": WHITE}


def box_mesh():
    """All faces share the light map, one beside the other, so they need `light_uvs`."""
    faces = SURFACES[-5:]
    width, height = faces[0].size
    positions, normals, uvs, indices = [], [], [], []
    for number, face in enumerate(faces):
        for u, v in ((0, 0), (1, 0), (1, 1), (0, 1)):
            at, normal = face.spot(u, v)
            positions.append([round(c, 4) for c in at])
            normals.append([round(c, 5) for c in normal])
            # Half a pixel inwards, or the light of the next face would shine through.
            x = number * width + 0.5 + u * (width - 1)
            uvs.append([round(x / (width * len(faces)), 5), round((0.5 + v * (height - 1)) / height, 5)])
        indices += [number * 4 + i for i in (0, 1, 2, 0, 2, 3)]
    geometry = {"type": "buffer", "positions": positions, "normals": normals, "light_uvs": uvs, "indices": indices}
    return {"geometry": geometry, "material": material("box", BOX_COLOR, roughness=0.6)}


def main():
    with Pool() as pool:
        direct = pool.map(first, range(len(SURFACES)))
        lights = direct
        for _ in range(BOUNCES):
            bounced = pool.map(bounce, [(i, lights) for i in range(len(SURFACES))], chunksize=1)
            bounced = [smooth(b, s.size, isinstance(s, Ball)) for b, s in zip(bounced, SURFACES)]
            lights = [[add(a, b) for a, b in zip(d, more)] for d, more in zip(direct, bounced)]
    for name, light in zip([*WALLS, "ball"], lights):
        save(name, light, SURFACES[[*WALLS, "ball"].index(name)].size)
    # The faces of the box beside each other.
    faces, (width, height) = lights[-5:], SURFACES[-1].size
    save("box", [p for y in range(height) for f in faces for p in f[y * width : (y + 1) * width]], (width * 5, height))

    placed = {
        "floor": ([0, 0, 0], [-90, 0, 0], GREY),
        "ceiling": ([0, S, 0], [90, 0, 0], GREY),
        "back": ([0, H, -H], [0, 0, 0], GREY),
        "left": ([-H, H, 0], [0, 90, 0], RED),
        "right": ([H, H, 0], [0, -90, 0], GREEN),
    }
    objects = [
        {
            "name": name,
            "position": position,
            "rotation": rotation,
            "mesh": {"geometry": {"type": "plane", "size": [S, S]}, "material": material(name, color)},
        }
        for name, (position, rotation, color) in placed.items()
    ]
    ball = {"type": "sphere", "radius": BALL["radius"], "segments": [48, 24]}
    objects += [
        {"name": "box", "mesh": box_mesh()},
        {
            "name": "ball",
            "position": BALL["at"],
            "mesh": {"geometry": ball, "material": material("ball", BALL_COLOR, "repeat", roughness=0.25)},
        },
        {
            "name": "lamp",
            "position": [0, S - 0.01, 0],
            "rotation": [90, 0, 0],
            "mesh": {
                "geometry": {"type": "plane", "size": [2 * LAMP, 2 * LAMP]},
                "material": {"type": "basic", "color": "#fff6e6"},
            },
        },
        {
            "name": "glint",
            "position": [0, S - 0.05, 0],
            "light": {"type": "point", "color": "#ffe9cc", "intensity": 8, "baked": True},
        },
    ]
    scene = {
        "version": 1,
        "background": "#000000",
        "camera": {"type": "perspective", "position": [0, H, 5.1], "look_at": [0, H, 0], "fov": 46},
        "tone_mapping": "neutral",
        "objects": objects,
    }
    text = json.dumps(scene, indent=2)
    (SCENES / "room.json").write_text(text + "\n")


if __name__ == "__main__":
    main()
