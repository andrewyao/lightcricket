"""Gives the man in figures.bin an ordinary build, in place.

    python3 scripts/loosen_clothes.py crates/art/assets/figures.bin

His kit is painted on his skin, so he plays in the shape he was sculpted in: a
superhero's. This hangs the shirt straight from the chest, thins the neck and
arms, and lets the trousers fall straight from the knee. The skeleton, and so
every pose, stays as it was, and so does the batter, who has clothes of his own.
Needs numpy.
"""

import struct
import sys
from pathlib import Path

import numpy as np

BODY, ARM = 1, 2
VERTEX = np.dtype([("pos", "<f4", 3), ("normal", "i1", 3), ("part", "u1"), ("uv", "<u2", 2), ("joints", "u1", 4), ("weights", "u1", 4)])

# By height, how many times as wide and as deep the trunk is made.
HEIGHT = [0.46, 0.54, 0.60, 0.65, 0.70, 0.75, 0.79, 0.83, 0.87]
WIDE = [1.00, 1.16, 1.24, 1.21, 1.06, 0.95, 0.94, 0.92, 0.92]
DEEP = [1.00, 1.06, 1.16, 1.06, 0.94, 0.90, 0.92, 0.95, 0.95]
# How many times as thick, from each limb's top to its end.
UPPER_ARM, FOREARM = (1.02, 1.06), (1.04, 1.02)
THIGH, SHIN = (1.0, 1.12), (1.2, 1.55)
ROUNDS = 14


def read(data):
    """The names of the joints, and the first body's mesh and where it is."""
    at = 8

    def get(form):
        nonlocal at
        out = struct.unpack_from("<" + form, data, at)
        at += struct.calcsize("<" + form)
        return out

    def name():
        nonlocal at
        (n,) = get("B")
        at += n
        return data[at - n : at].decode()

    assert data[:8] == b"LSFG\4\0\0\0", "not a version 4 LSFG file"
    (n,) = get("H")
    names = []
    for _ in range(n):
        names.append(name())
        at += 29
    for _ in range(get("B")[0]):
        name()
        at += 8
        (samples,) = get("H")
        moves = data[at : at + n]
        at += n + samples * n * 8 + sum(12 * (samples if m else 1) for m in moves)
    at += 5
    joints = {}
    for j in names:
        at += 28
        joints[j] = np.linalg.inv(np.vstack([np.reshape(get("12f"), (3, 4)), [0, 0, 0, 1]]))[:3, 3]
    (count,) = get("I")
    start = at
    verts = np.frombuffer(data, VERTEX, count, at).copy()
    at += verts.nbytes
    (count,) = get("I")
    return names, joints, start, verts, np.frombuffer(data, "<u2", count, at).reshape(-1, 3).astype(int)


def main():
    path = Path(sys.argv[1])
    data = path.read_bytes()
    names, joints, start, verts, tris = read(data)
    weight = np.zeros((len(verts), len(names)))
    for k in range(4):
        np.add.at(weight, (np.arange(len(verts)), verts["joints"][:, k]), verts["weights"][:, k] / 255)
    on = lambda *who: weight[:, [names.index(j) for j in who]].sum(1)
    trunk = on("pelvis", "spine_01", "spine_02", "spine_03", "clavicle_l", "clavicle_r", "neck_01")
    # Not the hairstyles, nor the skin of the head, hands and feet.
    cloth = np.isin(verts["part"], (BODY, ARM))
    soft = trunk + on(*(j + s for j in ("upperarm", "lowerarm", "thigh", "calf") for s in ("_l", "_r")))

    # Copies of a point along a seam move as one.
    where = np.round(verts["pos"].astype(float), 5)
    points, first, point = np.unique(where, axis=0, return_index=True, return_inverse=True)
    point = point.reshape(-1)
    moves = np.zeros(len(points))
    np.maximum.at(moves, point, np.where(cloth, soft, 0))
    fixed = np.zeros(len(points), bool)
    np.logical_or.at(fixed, point, ~cloth)
    moves[fixed] = 0
    waist = np.ptp(points[(abs(points[:, 1] - 0.62) < 0.02) & (moves > 0) & (trunk[first] > 0.5)][:, 0])
    assert waist < 0.17, "this man's clothes are loose already"

    corners = point[tris]
    edges = np.concatenate([corners[:, [0, 1]], corners[:, [1, 2]], corners[:, [2, 0]]])
    a, b = np.unique(np.concatenate([edges, edges[:, ::-1]]), axis=0).T
    near = np.bincount(a, minlength=len(points))[:, None].clip(1)
    at = points.copy()
    for _ in range(ROUNDS):
        mean = np.zeros_like(at)
        np.add.at(mean, a, at[b])
        at += (mean / near - at) * 0.5 * moves[:, None]

    moved = at.copy()
    y = at[:, 1]
    middle = -0.012
    share = (trunk[first] * moves)[:, None]
    shaped = np.stack([at[:, 0] * np.interp(y, HEIGHT, WIDE), y, middle + (at[:, 2] - middle) * np.interp(y, HEIGHT, DEEP)], 1)
    moved += (shaped - at) * share
    for upper, lower, end, above, below in (("upperarm", "lowerarm", "hand", UPPER_ARM, FOREARM), ("thigh", "calf", "foot", THIGH, SHIN)):
        for s in ("_l", "_r"):
            for top, bottom, thick in ((upper, lower, above), (lower, end, below)):
                p, q = joints[top + s], joints[bottom + s]
                along = (q - p) / np.linalg.norm(q - p)
                u = (at - p) @ along
                out = at - p - u[:, None] * along
                k = np.interp(u / np.linalg.norm(q - p), [0, 1], thick)
                moved += out * (k - 1)[:, None] * (on(top + s)[first] * moves)[:, None]

    face = np.cross(moved[corners[:, 1]] - moved[corners[:, 0]], moved[corners[:, 2]] - moved[corners[:, 0]])
    normal = np.zeros_like(moved)
    for k in range(3):
        np.add.at(normal, corners[:, k], face)
    normal /= np.linalg.norm(normal, axis=1, keepdims=True).clip(1e-12)
    changed = moves[point] > 0
    keep = moves[point][:, None]
    verts["pos"][changed] = moved[point][changed]
    turned = normal[point] * keep + verts["normal"] / 127 * (1 - keep)
    turned /= np.linalg.norm(turned, axis=1, keepdims=True).clip(1e-9)
    verts["normal"][changed] = np.round(turned * 127)[changed]
    path.write_bytes(data[:start] + verts.tobytes() + data[start + verts.nbytes :])


main()
