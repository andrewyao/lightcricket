"""Models the batting gloves in gloves.bin: a fist closed round the handle.

Run by scripts/bake-batter.sh as

    blender -b -P bake_gloves.py -- gloves.bin

Each glove is in metres in the handle's frame: the handle runs along Y
through the origin, +Y toward the blade and +Z toward the wrist. A left hand
with its thumb toward the blade has its back to -X; the right is its mirror.
"""

import struct
import sys
import zlib
from math import cos, radians, sin
from pathlib import Path

import bpy
import numpy as np

HANDLE = 0.018
FINGER = 0.0125
VOXEL = 0.0026
FACES = 1500
# How far the hand slants up the handle from straight across it, in degrees.
SLANT = 70


def on_handle(degrees, y, out=0.0):
    """Round the handle from the back of the hand, by way of the knuckles."""
    r, a = HANDLE + FINGER * 0.9 + out, radians(degrees)
    return (-cos(a) * r, y, -sin(a) * r)


def slanted(p):
    """The hand runs up the handle from the knuckles to the wrist."""
    x, y, z = p
    a = radians(SLANT) * min(max((z - 0.012) / 0.04, 0), 1)
    return (x, y * cos(a) - z * sin(a), y * sin(a) + z * cos(a))


def pads():
    """The glove's padded parts, each a run of round-ended rolls."""
    for y, tip, size in [(0.034, 172, 1.0), (0.0115, 200, 1.04), (-0.0115, 200, 1.0), (-0.0335, 188, 0.92)]:
        r = FINGER * size
        yield [slanted((-0.036, y * 0.95, 0.03)), (-0.0385, y, -0.008)], r * 1.12
        for a, b in [(28, 68), (92, 132), (155, tip)]:
            yield [on_handle(a, y, 0.001), on_handle(b, y, 0.001)], r
    # The thumb, over the top of the fingertips.
    yield [slanted((-0.024, 0.02, 0.052)), (0.004, 0.026, 0.036)], 0.0155
    yield [(0.01, 0.03, 0.034), (0.034, 0.042, 0.016)], 0.013
    # The palm, its heel, and the wrist.
    yield [slanted((-0.033, 0.026, 0.02)), slanted((-0.026, 0.02, 0.06))], 0.018
    yield [slanted((-0.033, -0.026, 0.02)), slanted((-0.026, -0.018, 0.06))], 0.018
    yield [slanted((-0.031, 0.0, 0.015)), slanted((-0.024, 0.0, 0.066))], 0.02
    yield [slanted((-0.022, 0.012, 0.06)), slanted((-0.018, 0.009, 0.072))], 0.021
    yield [slanted((-0.022, -0.012, 0.06)), slanted((-0.018, -0.009, 0.072))], 0.021


def roll(a, b, radius, rings=8, sides=16):
    a, b = np.array(a), np.array(b)
    along = (b - a) / np.linalg.norm(b - a)
    side = np.cross(along, [0.3, 0.9, 0.2])
    side /= np.linalg.norm(side)
    up = np.cross(along, side)
    points = []
    for end, sign in ((a, -1), (b, 1)):
        for i in range(rings):
            t = (i if sign > 0 else rings - 1 - i) / (rings - 0.5) * np.pi / 2
            for k in range(sides):
                s = 2 * np.pi * k / sides
                points.append(end + radius * (along * sign * np.sin(t) + np.cos(t) * (side * np.cos(s) + up * np.sin(s))))
    n = 2 * rings
    faces = [
        (i * sides + k, i * sides + (k + 1) % sides, (i + 1) * sides + (k + 1) % sides, (i + 1) * sides + k)
        for i in range(n - 1)
        for k in range(sides)
    ]
    faces += [tuple(range(sides))[::-1], tuple(range((n - 1) * sides, n * sides))]
    return points, faces


def modelled():
    points, faces = [], []
    for (a, b), radius in pads():
        p, f = roll(a, b, radius)
        faces += [tuple(i + len(points) for i in face) for face in f]
        points += p
    mesh = bpy.data.meshes.new("glove")
    mesh.from_pydata([tuple(p) for p in points], [], faces)
    glove = bpy.data.objects.new("glove", mesh)
    bpy.context.scene.collection.objects.link(glove)
    remesh = glove.modifiers.new("one skin", "REMESH")
    remesh.mode, remesh.voxel_size = "VOXEL", VOXEL
    smooth = glove.modifiers.new("soft", "SMOOTH")
    smooth.factor, smooth.iterations = 0.5, 3
    bpy.context.view_layer.update()
    whole = glove.evaluated_get(bpy.context.evaluated_depsgraph_get())
    count = sum(len(p.vertices) - 2 for p in whole.data.polygons)
    fewer = glove.modifiers.new("fewer", "DECIMATE")
    fewer.ratio = FACES / count
    done = glove.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    done.calc_loop_triangles()
    pos = np.array([v.co for v in done.vertices])
    normal = np.array([v.normal for v in done.vertices])
    tris = np.array([t.vertices for t in done.loop_triangles])
    return pos, normal, tris


def shade(pos, normal):
    """How open each point is, 0 in a crease between rolls to 1."""
    away = pos[None] - pos[:, None]
    far = np.linalg.norm(away, axis=2) + 1e-6
    above = np.einsum("ijk,ik->ij", away, normal) / far
    near = far < 0.016
    hidden = (np.clip(above, 0, 1) * near).sum(1) / near.sum(1)
    return np.clip(1 - hidden * 2.6, 0, 1)


def png(rows):
    h, w, _ = rows.shape
    raw = b"".join(b"\0" + row.tobytes() for row in rows)
    part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    head = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", head) + part(b"IDAT", zlib.compress(raw, 9)) + part(b"IEND", b"")


def write(path):
    pos, normal, tris = modelled()
    # The picture runs from a crease's grey to white.
    ramp = np.linspace(110, 238, 128).astype(np.uint8)
    layer = png(np.repeat(np.tile(ramp, (128, 1))[..., None], 3, 2))
    out = [b"LSPR", struct.pack("<IHB", 1, 128, 1), struct.pack("<I", len(layer)), layer, b"\2"]
    form = np.dtype([("pos", "<f4", 3), ("normal", "i1", 4), ("uv", "<f4", 2), ("extra", "u1", 4)])
    u = 0.02 + 0.96 * shade(pos, normal)
    for name, mirror, order in (("glove-l", 1, [0, 1, 2]), ("glove-r", -1, [0, 2, 1])):
        v = np.zeros(len(pos), form)
        v["pos"], v["uv"], v["extra"] = pos * [mirror, 1, 1], np.stack([u, np.full(len(u), 0.5)], 1), [0, 255, 0, 0]
        v["normal"][:, :3] = np.round(normal * [mirror, 1, 1] * 127)
        t = tris[:, order].astype("<u2")
        out += [bytes([len(name)]), name.encode(), struct.pack("<I", len(v)), v.tobytes(), struct.pack("<I", t.size), t.tobytes()]
    path.write_bytes(b"".join(out))
    print(f"gloves: {len(pos)} vertices, {len(tris)} faces each, {path.stat().st_size} bytes")


write(Path(sys.argv[sys.argv.index("--") + 1]))
