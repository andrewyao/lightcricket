"""Gives the man and the batter in figures.bin an ordinary build, in place.

    python3 scripts/loosen_clothes.py crates/art/assets/figures.bin

His kit is painted on his skin, so he plays in the shape he was sculpted in: a
superhero's. This hangs the shirt straight from the chest, thins the neck and
arms, and lets the trousers fall straight from the knee. The batter's own shirt
is as deep in the chest: his is flattened, his arms thinned, and his elbows made
to bend at the joint instead of pinching like a hose. The skeleton, and so every
pose, stays as it was. Whoever it has already done is left alone.
Needs numpy.
"""

import struct
import sys
from pathlib import Path
from typing import NamedTuple

import numpy as np

BODY, ARM, SUIT = 1, 2, 4
VERTEX = np.dtype([("pos", "<f4", 3), ("normal", "i1", 3), ("part", "u1"), ("uv", "<u2", 2), ("joints", "u1", 4), ("weights", "u1", 4)])


class Build(NamedTuple):
    """How many times as wide and as deep the trunk is made, by height, and how
    many times as thick each limb is from its top to its end."""

    height: list
    wide: list
    deep: list
    upper_arm: tuple
    forearm: tuple
    thigh: tuple
    shin: tuple
    # How far ahead of the spine the trunk's middle is.
    middle: float
    # How many times the cloth is smoothed.
    rounds: int
    # Whether the cloth has open edges to keep.
    hems: bool
    # Whether the trunk, this wide and deep at the waist and chest, is done.
    done: object


MAN = Build(
    height=[0.46, 0.54, 0.60, 0.65, 0.70, 0.75, 0.79, 0.83, 0.87],
    wide=[1.00, 1.16, 1.24, 1.21, 1.06, 0.95, 0.94, 0.92, 0.92],
    deep=[1.00, 1.06, 1.16, 1.06, 0.94, 0.90, 0.92, 0.95, 0.95],
    upper_arm=(1.02, 1.06),
    forearm=(1.04, 1.02),
    thigh=(1.0, 1.12),
    shin=(1.2, 1.55),
    middle=-0.012,
    rounds=14,
    hems=False,
    done=lambda waist, chest: waist >= 0.17,
)
# His pads are strapped to his shins, which stay as they are.
BATTER = Build(
    height=[0.46, 0.54, 0.60, 0.65, 0.70, 0.75, 0.79, 0.83, 0.87],
    wide=[1.00, 1.00, 1.03, 1.03, 0.98, 0.93, 0.90, 0.90, 0.92],
    deep=[1.00, 0.94, 0.88, 0.83, 0.80, 0.80, 0.84, 0.92, 0.95],
    upper_arm=(0.90, 0.90),
    forearm=(0.90, 1.0),
    thigh=(1.0, 1.08),
    shin=(1.0, 1.0),
    middle=-0.0144,
    rounds=6,
    hems=True,
    done=lambda waist, chest: chest < 0.155,
)


def read(data):
    """The names of the joints, and each body's joints, mesh, and where that is."""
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
    (count,) = get("B")
    bodies = []
    for _ in range(count):
        at += 4
        joints = {}
        for j in names:
            at += 28
            joints[j] = np.linalg.inv(np.vstack([np.reshape(get("12f"), (3, 4)), [0, 0, 0, 1]]))[:3, 3]
        (count,) = get("I")
        start = at
        verts = np.frombuffer(data, VERTEX, count, at).copy()
        at += verts.nbytes
        (count,) = get("I")
        bodies.append((joints, start, verts, np.frombuffer(data, "<u2", count, at).reshape(-1, 3).astype(int)))
        at += 2 * count
        (count,) = get("I")
        at += count
    return names, bodies


def loosen(names, joints, verts, tris, build):
    """Gives `verts` this build, and says whether they needed it."""
    weight = np.zeros((len(verts), len(names)))
    for k in range(4):
        np.add.at(weight, (np.arange(len(verts)), verts["joints"][:, k]), verts["weights"][:, k] / 255)
    on = lambda *who: weight[:, [names.index(j) for j in who]].sum(1)
    trunk = on("pelvis", "spine_01", "spine_02", "spine_03", "clavicle_l", "clavicle_r", "neck_01")
    # Not the hairstyles, nor the skin of the head, hands and feet.
    cloth = np.isin(verts["part"], (BODY, ARM, SUIT))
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
    across = lambda y, axis: np.ptp(points[(abs(points[:, 1] - y) < 0.02) & (moves > 0) & (trunk[first] > 0.5)][:, axis])
    if build.done(across(0.62, 0), across(0.70, 2)):
        return False

    corners = point[tris]
    edges = np.concatenate([corners[:, [0, 1]], corners[:, [1, 2]], corners[:, [2, 0]]])
    a, b = np.unique(np.concatenate([edges, edges[:, ::-1]]), axis=0).T
    near = np.bincount(a, minlength=len(points))[:, None].clip(1)
    # An open edge stays put, or smoothing would draw it back from the cloth
    # it lies over.
    ends = np.sort(edges, axis=1)
    pairs, uses = np.unique(ends, axis=0, return_counts=True)
    soften = moves.copy()
    if build.hems:
        soften[pairs[uses == 1]] = 0
    at = points.copy()
    for _ in range(build.rounds):
        mean = np.zeros_like(at)
        np.add.at(mean, a, at[b])
        at += (mean / near - at) * 0.5 * soften[:, None]

    moved = at.copy()
    y = at[:, 1]
    middle = build.middle
    share = (trunk[first] * moves)[:, None]
    shaped = np.stack([at[:, 0] * np.interp(y, build.height, build.wide), y, middle + (at[:, 2] - middle) * np.interp(y, build.height, build.deep)], 1)
    moved += (shaped - at) * share
    for upper, lower, end, above, below in (("upperarm", "lowerarm", "hand", build.upper_arm, build.forearm), ("thigh", "calf", "foot", build.thigh, build.shin)):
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
    return True


# How far either side of the elbow the skin bends, in metres of a body 1 m tall,
# how many times as wide again the arm is there, which a bend takes back, and how
# far out its point is.
BENDS, WIDER, POINT = 0.012, 0.2, 0.003


def joint_elbows(names, joints, verts):
    """Bends the batter's arms at the elbow alone, and says whether they needed
    it. Skin that follows both bones pulls in toward the joint as they bend: over
    too long a stretch, the arm goes thin."""
    weight = np.zeros((len(verts), len(names)))
    for k in range(4):
        np.add.at(weight, (np.arange(len(verts)), verts["joints"][:, k]), verts["weights"][:, k] / 255)
    needed = False
    for s in ("_l", "_r"):
        upper, lower = names.index("upperarm" + s), names.index("lowerarm" + s)
        shoulder, elbow, wrist = (joints[j + s] for j in ("upperarm", "lowerarm", "hand"))
        unit = lambda v: v / np.linalg.norm(v)
        above, below = unit(elbow - shoulder), unit(wrist - elbow)
        through, back = unit(above + below), unit(above - below)
        x = (verts["pos"] - elbow) @ through
        arm = weight[:, upper] + weight[:, lower]
        near = (arm > 0.5) & (abs(x) < 0.09)
        shared = near & (abs(x) > 2 * BENDS) & (np.minimum(weight[:, upper], weight[:, lower]) > 0.1)
        if not shared.any():
            continue
        needed = True
        u = np.clip(x / BENDS * 0.5 + 0.5, 0, 1)
        share = arm * u * u * (3 - 2 * u)
        weight[near, upper], weight[near, lower] = (arm - share)[near], share[near]
        out = verts["pos"] - elbow - x[:, None] * through
        facing = (out / np.linalg.norm(out, axis=1, keepdims=True).clip(1e-6)) @ back
        bell = np.exp(-((x / 0.018) ** 2)) * near * arm
        verts["pos"] += (out * WIDER * bell[:, None] + back * (POINT * bell * facing.clip(0, 1) ** 2)[:, None]).astype("<f4")
    if needed:
        order = np.argsort(-weight, axis=1, kind="stable")[:, :4]
        w = np.take_along_axis(weight, order, 1)
        w = np.round(w / w.sum(1, keepdims=True) * 255).astype(int)
        w[:, 0] += 255 - w.sum(1)
        verts["joints"], verts["weights"] = order, w
    return needed


def main():
    path = Path(sys.argv[1])
    data = path.read_bytes()
    names, bodies = read(data)
    for who, build, (joints, start, verts, tris) in zip(("man", "batter"), (MAN, BATTER), bodies):
        changed = loosen(names, joints, verts, tris, build)
        if who == "batter":
            changed |= joint_elbows(names, joints, verts)
        if changed:
            data = data[:start] + verts.tobytes() + data[start + verts.nbytes :]
            print(f"{who}: loosened")
        else:
            print(f"{who}: loose already")
    path.write_bytes(data)


main()
