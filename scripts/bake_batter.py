"""Bakes the batter: the second body in figures.bin, and the gloves in gloves.bin.

Run it through scripts/bake-batter.sh, which fetches the models.

    blender -b -P bake_batter.py -- figures.bin <models dir> gloves.bin

The shirt, arms and shoes are Mint's cricket player, the helmet and pads
Mint's own, and the head and trousers the man already in figures.bin. All of
it is one mesh on the man's skeleton and bones, so whatever poses him poses
the batter. The player's hands were modelled holding a bat: one becomes both
gloves, which the game fixes to the bat's handle.
"""

import struct
import sys
import zlib
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

# `figure::part` codes.
AS_IS, BODY, ARM, HAIR_COLOUR, SUIT = 0, 1, 2, 3, 4
# The linear luminance the shader dyes from: `DYE_LUMA` in its figure shader.
DYE = 0.05
LUMA = np.array([0.2126, 0.7152, 0.0722])
# Metres a figure one unit tall stands in the game: `people::SCALE`.
METRES = 1.85
# The player in the man's units: scaled, then stood on the ground and centred.
SCALE, CENTRE = 0.536, np.array([0.105, 0.951, 0.0])
ATLAS = 1024

VERTEX = np.dtype([("pos", "<f4", 3), ("normal", "i1", 3), ("part", "u1"), ("uv", "<u2", 2), ("joints", "u1", 4), ("weights", "u1", 4)])


def linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def srgb(c):
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - 0.055)


GREY = float(srgb(np.array(DYE)))


class Reader:
    def __init__(self, data):
        self.data, self.at = data, 0

    def take(self, n):
        assert self.at + n <= len(self.data), "truncated"
        self.at += n
        return self.data[self.at - n : self.at]

    def get(self, form):
        return struct.unpack("<" + form, self.take(struct.calcsize("<" + form)))

    def name(self):
        return self.take(self.get("B")[0]).decode()


class Man:
    """The first body of an LSFG file, and the bytes before and of it."""

    def __init__(self, path):
        r = Reader(path.read_bytes())
        assert r.take(4) == b"LSFG" and r.get("I")[0] == 4, "not a version 4 LSFG file"
        n = r.get("H")[0]
        self.joint, self.parent = {}, []
        for j in range(n):
            self.joint[r.name()] = j
            self.parent.append(r.get("B")[0])
            r.take(28)
        for _ in range(r.get("B")[0]):
            r.name(), r.take(8)
            samples, moves = r.get("H")[0], r.take(n)
            r.take(samples * n * 8 + sum(12 * (samples if m else 1) for m in moves))
        self.head = r.data[: r.at]
        assert r.get("B")[0] in (1, 2)
        start = r.at
        self.stride, self.rest, rows = r.take(4), [], []
        for _ in range(n):
            self.rest.append(r.take(28))
            rows.append(np.vstack([np.array(r.get("12f")).reshape(3, 4), [0, 0, 0, 1]]))
        self.inverse_bind = np.array(rows)
        self.bind = np.linalg.inv(self.inverse_bind)
        self.verts = np.frombuffer(r.take(r.get("I")[0] * VERTEX.itemsize), VERTEX).copy()
        self.tris = np.frombuffer(r.take(r.get("I")[0] * 2), "<u2").reshape(-1, 3).astype(int)
        self.png = r.take(r.get("I")[0])
        self.body = r.data[start : r.at]
        self.weights = np.zeros((len(self.verts), n))
        for k in range(4):
            np.add.at(self.weights, (np.arange(len(self.verts)), self.verts["joints"][:, k]), self.verts["weights"][:, k] / 255)

    def at(self, name):
        return self.bind[self.joint[name]][:3, 3]

    def below(self, name):
        """`name` and every joint hanging from it."""
        found = {self.joint[name]}
        for j, p in enumerate(self.parent):
            if p in found:
                found.add(j)
        return sorted(found)

    def mostly(self, *names):
        return np.isin(self.weights.argmax(1), [self.joint[n] for n in names])


def pixels(image):
    w, h = image.size
    assert w == h
    px = np.empty(w * h * 4, np.float32)
    image.pixels.foreach_get(px)
    return px.reshape(h, w, 4)[::-1, :, :3].clip(0, 1).astype(float)


class Model:
    """A one-mesh GLB, +Y up and +Z ahead, with the sRGB colour of its texture."""

    def __init__(self, path, keep=1.0):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(path))
        (ob,) = [o for o in bpy.context.scene.objects if o.type == "MESH"]
        if keep < 1:
            # Welded first, or the mesh would crack along its texture seams.
            mesh = bmesh.new()
            mesh.from_mesh(ob.data)
            bmesh.ops.remove_doubles(mesh, verts=mesh.verts, dist=1e-5)
            mesh.to_mesh(ob.data)
            mesh.free()
            ob.modifiers.new("fewer", "DECIMATE").ratio = keep
            ob.data = bpy.data.meshes.new_from_object(ob.evaluated_get(bpy.context.evaluated_depsgraph_get()))
            ob.modifiers.clear()
            ob.data.shade_smooth()
        m = ob.data
        m.calc_loop_triangles()
        loops = np.array([i for t in m.loop_triangles for i in t.loops])
        world = np.array(ob.matrix_world)
        y_up = lambda v: np.stack([v[:, 0], v[:, 2], -v[:, 1]], 1)
        vert = np.array([l.vertex_index for l in m.loops])[loops]
        pos = y_up(np.array([v.co[:] for v in m.vertices])[vert] @ world[:3, :3].T + world[:3, 3])
        normal = y_up(np.array([n.vector[:] for n in m.corner_normals])[loops] @ np.linalg.inv(world[:3, :3]))
        normal /= np.linalg.norm(normal, axis=1, keepdims=True).clip(1e-9)
        uv = np.array([d.uv[:] for d in m.uv_layers.active.data])[loops]
        uv[:, 1] = 1 - uv[:, 1]
        _, first, back = np.unique(np.round(np.hstack([pos, normal, uv]), 5), axis=0, return_index=True, return_inverse=True)
        self.pos, self.normal, self.uv, self.tris = pos[first], normal[first], uv[first], back.reshape(-1, 3)
        # Copies of one point along a seam share a `point`.
        self.point = np.unique(np.round(self.pos, 5), axis=0, return_inverse=True)[1].reshape(-1)
        self.points = self.point.max() + 1
        (bsdf,) = [n for n in m.materials[0].node_tree.nodes if n.type == "BSDF_PRINCIPLED"]
        self.image = pixels(self.texture(bsdf.inputs["Base Color"]))
        side = len(self.image)
        u, v = (self.uv * side).astype(int).clip(0, side - 1).T
        self.colour = self.image[v, u]
        self.luma = self.colour @ LUMA
        self.saturation = np.ptp(self.colour, axis=1) / self.colour.max(1).clip(1e-3)

    def texture(self, socket):
        for link in socket.links:
            if link.from_node.type == "TEX_IMAGE":
                return link.from_node.image
            for s in link.from_node.inputs:
                if found := self.texture(s):
                    return found
        return None

    def pieces(self, tris):
        """Which connected piece each point is in, over `tris`."""
        corners, label = self.point[tris], np.arange(self.points)
        while True:
            new = label.copy()
            for k in range(3):
                np.minimum.at(new, corners[:, k], label[corners].min(1))
            new = new[new]
            if (new == label).all():
                return label[self.point]
            label = new

    def edges(self):
        c = self.point[self.tris]
        e = np.concatenate([c[:, [0, 1]], c[:, [1, 2]], c[:, [2, 0]]])
        return np.unique(np.concatenate([e, e[:, ::-1]]), axis=0)

    def smoothed(self, values, rounds):
        """Per-point `values`, each moved half way to its neighbours' mean."""
        a, b = self.edges().T
        n = np.bincount(a, minlength=self.points)[:, None].clip(1)
        for _ in range(rounds):
            mean = np.zeros_like(values)
            np.add.at(mean, a, values[b])
            values = (values + mean / n) / 2
        return values


def texels(uv, tris, side, spread=1.5):
    """The texels of a `side` square texture that `tris` draw from."""
    out = np.zeros((side, side), bool)
    for t in uv[tris] * side:
        a, b, c = t
        if (b - a)[0] * (c - a)[1] < (b - a)[1] * (c - a)[0]:
            b, c = c, b
        lo = np.floor(t.min(0) - spread).astype(int).clip(0, side - 1)
        hi = np.ceil(t.max(0) + spread).astype(int).clip(0, side - 1)
        y, x = np.mgrid[lo[1] : hi[1] + 1, lo[0] : hi[0] + 1]
        inside = np.ones(x.shape, bool)
        for p, q in ((a, b), (b, c), (c, a)):
            d = q - p
            inside &= d[0] * (y + 0.5 - p[1]) - d[1] * (x + 0.5 - p[0]) >= -spread * np.hypot(*d)
        out[y[inside], x[inside]] = True
    return out


def dyed(image, where, each=False):
    """`image` at `where`, made ready for the shader to dye: its shading about
    `DYE`, in grey, or in `each` channel so skin keeps its warmth."""
    lit = linear(image[where])
    if not each:
        lit = (lit @ LUMA)[:, None]
    image[where] = srgb((lit / np.median(lit, axis=0)).clip(0.6, 1.3) * DYE)


def resized(image, side):
    """`image` at `side` texels square, averaging what each covers."""
    n = 4
    y, x = [((np.arange(side * n) + 0.5) / (side * n) * s).astype(int) for s in image.shape[:2]]
    return image[y][:, x].reshape(side, n, side, n, 3).mean((1, 3))


def png(image):
    a = (image.clip(0, 1) * 255 + 0.5).astype(np.uint8).astype(np.int16)
    h, w, _ = a.shape
    left, up = np.zeros_like(a), np.zeros_like(a)
    left[:, 1:], up[1:] = a[:, :-1], a[:-1]
    tries = np.stack([a, a - left, a - up, a - (left + up) // 2]).astype(np.uint8).reshape(4, h, -1)
    best = np.abs(tries.astype(np.int8).astype(int)).sum(2).argmin(0)
    rows = b"".join(bytes([f]) + tries[f, y].tobytes() for y, f in enumerate(best))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def compact(tris):
    used, back = np.unique(tris, return_inverse=True)
    return used, back.reshape(-1, 3)


class Body:
    """The batter's mesh and atlas, as its parts go in."""

    def __init__(self, joints):
        self.joints, self.verts, self.tris, self.count = joints, [], [], 0
        self.atlas = np.full((ATLAS, ATLAS, 3), GREY)

    def tile(self, image, corner, side):
        """Puts `image` in the atlas, and says where its uv lands."""
        self.atlas[corner[1] : corner[1] + side, corner[0] : corner[0] + side] = resized(image, side)
        return lambda uv: (np.array(corner) + uv * side) / ATLAS

    def add(self, pos, normal, uv, weights, part, tris):
        used, tris = compact(tris)
        v = np.zeros(len(used), VERTEX)
        v["pos"], v["part"] = pos[used], part
        v["normal"] = np.round(normal[used] * 127)
        v["uv"] = np.round(uv[used].clip(0, 1) * 65535)
        w = weights[used]
        order = np.argsort(-w, 1)[:, :4]
        w = np.take_along_axis(w, order, 1)
        w = np.floor(w / w.sum(1, keepdims=True) * 255).astype(int)
        w[:, 0] += 255 - w.sum(1)
        v["joints"], v["weights"] = order, w
        self.verts.append(v)
        self.tris.append(tris + self.count)
        self.count += len(v)
        print(f"  part {part}: {len(v)} vertices, {len(tris)} triangles")

    def rigid(self, joint, n):
        w = np.zeros((n, self.joints))
        w[:, joint] = 1
        return w


def bone(q0, q1, p0, p1):
    """Takes the bone q0-q1 onto p0-p1, stretched along itself; then the
    same turn without the stretch, about its far end."""
    u, v = q1 - q0, p1 - p0
    a, b = np.linalg.norm(u), np.linalg.norm(v)
    u, v = u / a, v / b
    turn = np.array(Vector(u).rotation_difference(Vector(v)).to_matrix())
    along, beyond = np.eye(4), np.eye(4)
    along[:3, :3] = turn @ (np.eye(3) + np.outer(u, u) * (b / a - 1))
    along[:3, 3] = p0 - along[:3, :3] @ q0
    beyond[:3, :3] = turn
    beyond[:3, 3] = p1 - turn @ q1
    return along, beyond


def moved(mats, weights, pos):
    return np.einsum("vj,jab,vb->va", weights, mats, np.c_[pos, np.ones(len(pos))])[:, :3]


def player_joints(man):
    """What takes each joint's part of the player, as he was modelled, onto
    the man's bind pose, and which joints are in the arms."""
    here = lambda x, y, z: SCALE * np.array([x, y + CENTRE[1], z])
    to_bind, arm = np.tile(np.eye(4), (len(man.parent), 1, 1)), np.zeros(len(man.parent), bool)
    # Where the player's joints are, measured on his mesh.
    for side, elbow, wrist in (("_l", here(0.285, 0.31, -0.088), here(0.275, 0.135, 0.03)), ("_r", here(-0.262, 0.31, -0.095), here(-0.303, 0.12, -0.052))):
        upper, lower, hand = ("upperarm" + side, "lowerarm" + side, "hand" + side)
        to_bind[man.joint[upper]], _ = bone(man.at(upper), elbow, man.at(upper), man.at(lower))
        to_bind[man.joint[lower]], beyond = bone(elbow, wrist, man.at(lower), man.at(hand))
        to_bind[man.below(hand)] = beyond
        arm[man.below(upper)] = True
    for side, x in (("_l", 1), ("_r", -1)):
        to_bind[man.below("foot" + side), :3, 3] = man.at("foot" + side) - here(0.157 * x, -0.865, -0.07)
    return to_bind, arm


def player_weights(man, player, pos, to_bind, arm):
    """Each point's weights, from the nearest skin of the man in the
    player's pose."""
    skin = man.tris[np.isin(man.verts["part"][man.tris], (BODY, ARM)).all(1)]
    posed = moved(np.linalg.inv(to_bind), man.weights, man.verts["pos"])
    tree = BVHTree.FromPolygons(posed.tolist(), skin.tolist())
    theirs = man.weights.copy()
    for side in ("_l", "_r"):  # No hands: the forearm runs to the wrist.
        hand = man.below("hand" + side)
        theirs[:, man.joint["lowerarm" + side]] += theirs[:, hand].sum(1)
        theirs[:, hand] = 0
        # The shirt hangs from the hips: a stride would pull its hem to a point.
        theirs[:, man.joint["pelvis"]] += theirs[:, man.joint["thigh" + side]]
        theirs[:, man.joint["thigh" + side]] = 0
    at = np.zeros((player.points, 3))
    at[player.point] = pos
    w = np.zeros((player.points, len(man.parent)))
    for i, p in enumerate(at):
        hit, _, face, _ = tree.find_nearest(Vector(p))
        a, b, c = posed[skin[face]]
        s, t = np.linalg.lstsq(np.stack([b - a, c - a], 1), np.array(hit) - a, rcond=None)[0]
        mix = np.array([1 - s - t, s, t]).clip(0, 1)
        w[i] = mix / mix.sum() @ theirs[skin[face]]

    # His hands hung beside the shirt: below the armpit a point is on an arm
    # or on the body, never both.
    x, y = at[:, 0] / SCALE, at[:, 1] / SCALE - CENTRE[1]
    low, outside = y < ARMPIT, beyond_shirt(x, y)

    def parted(w):
        w = w.copy()
        w[np.ix_(low & ~outside, arm)] = 0
        w[np.ix_(low & outside & (y > 0), ~arm)] = 0
        bare = w.sum(1) < 1e-6
        w[bare & outside, man.joint["lowerarm_l"]] = (at[bare & outside, 0] > 0) * 1.0
        w[bare & outside, man.joint["lowerarm_r"]] = (at[bare & outside, 0] <= 0) * 1.0
        w[bare & ~outside, man.joint["spine_02"]] = 1
        return w / w.sum(1, keepdims=True)

    return parted(player.smoothed(parted(w), 6))


# In the player's own units: the height his arms part from his shirt, and how
# far out from his middle they then hang.
ARMPIT, ARM_X = 0.33, 0.19


def beyond_shirt(x, y):
    """Whether a point is on an arm, below the armpit. His right elbow is
    tucked in closer than his shirt is wide at the hem."""
    return np.abs(x) > np.where((x < 0) & (y > 0.2), 0.175, ARM_X)


def mend_shirt(player, off_body):
    """The hand on the bat lay against the left of his shirt, and tore it
    coming off: the right side, mirrored, takes its place."""
    x, y = player.pos[:, 0] + CENTRE[0], player.pos[:, 1]
    middle = y[player.tris].mean(1)
    side = (np.abs(x[player.tris]) < ARM_X).all(1) & (middle > 0)
    torn = side & (middle < 0.2) & (x[player.tris].mean(1) > 0)
    # Higher than the tear, so that no gap shows between the two.
    whole = player.tris[side & (middle < 0.23) & (x[player.tris] < 0).any(1) & ~off_body[player.tris].any(1)]
    used, tris = compact(whole)
    flip = np.array([-1, 1, 1])
    n = len(player.pos)
    player.pos = np.concatenate([player.pos, player.pos[used] * flip - [2 * CENTRE[0], 0, 0]])
    player.normal = np.concatenate([player.normal, player.normal[used] * flip])
    player.point = np.concatenate([player.point, player.point[used] + player.points])
    player.points *= 2
    for name in ("uv", "colour", "luma", "saturation"):
        values = getattr(player, name)
        setattr(player, name, np.concatenate([values, values[used]]))
    player.tris = np.concatenate([player.tris[~torn], tris[:, ::-1] + n])
    return np.concatenate([off_body, np.zeros(len(used), bool)])


def glove_of(player):
    """The hand on the bat, off it: its triangles, and its points in metres
    in the handle's frame, +Y toward the blade and +Z toward the wrist."""
    x, y, z = player.pos.T
    wood = (player.saturation > 0.35) & (y < -0.05) & (y > -0.52) & (x > 0.13)
    middle = player.pos[wood].mean(0)
    along = np.linalg.svd(player.pos[wood] - middle, full_matrices=False)[2][0]
    along *= -np.sign(along[1])
    from_axis = np.linalg.norm(np.cross(player.pos - middle, along), axis=1)
    dark = player.luma < 0.3
    bat = wood | (dark & (from_axis < 0.045) & (y > -0.2))
    cuff = dark & (np.abs(x + CENTRE[0]) > 0.2) & (y > 0.05) & (y < 0.2)
    loose = player.tris[~(bat | cuff)[player.tris].any(1)]
    piece = player.pieces(loose)
    inside = np.unique(loose)
    inside = inside[(x[inside] > 0.12) & (y[inside] > 0.02) & (y[inside] < 0.1) & (z[inside] > 0.05)]
    hand = loose[piece[loose[:, 0]] == np.bincount(piece[inside]).argmax()]
    off_body = bat | cuff
    off_body[hand] = True

    centre = player.pos[np.unique(hand)].mean(0)
    origin = middle + along * ((centre - middle) @ along)
    wrist = player.pos[cuff & (x > 0)].mean(0) - origin
    wrist -= along * (wrist @ along)
    wrist /= np.linalg.norm(wrist)
    frame = np.stack([np.cross(along, wrist), along, wrist], 1)
    pos = (player.pos - origin) @ frame * SCALE * METRES
    stub = (pos[:, 1] < -0.06) | (pos[:, 1] > 0.075) | ((player.luma < 0.45) & (from_axis < 0.04))
    hand = hand[~stub[hand].any(1)]
    piece = player.pieces(hand)
    hand = hand[piece[hand[:, 0]] == np.bincount(piece[hand[:, 0]]).argmax()]
    return hand, pos, player.normal @ frame, off_body


def write_gloves(path, player, hand, pos, normal):
    used, tris = compact(hand)
    uv = player.uv[used]
    lo, size = uv.min(0), np.ptp(uv, axis=0).max() * 1.001
    side = len(player.image)
    x, y = (lo * side).astype(int)
    n = int(np.ceil(size * side)) + 1
    grey = np.repeat((player.image @ LUMA)[..., None], 3, 2)
    mean = grey[texels(player.uv, hand, side)].mean()
    image = np.where(texels(player.uv, hand, side, 3)[..., None], grey, mean)
    crop = np.full((n, n, 3), mean)
    part = image[y : y + n, x : x + n]
    crop[: part.shape[0], : part.shape[1]] = part
    uv = (uv * side - [x, y]) / n
    layer = png(resized(crop, 128))
    out = [b"LSPR", struct.pack("<IHB", 1, 128, 1), struct.pack("<I", len(layer)), layer, b"\2"]
    form = np.dtype([("pos", "<f4", 3), ("normal", "i1", 4), ("uv", "<f4", 2), ("extra", "u1", 4)])
    for name, mirror, order in (("glove-l", 1, [0, 1, 2]), ("glove-r", -1, [0, 2, 1])):
        v = np.zeros(len(used), form)
        v["pos"], v["uv"], v["extra"] = pos[used] * [mirror, 1, 1], uv, [0, 255, 0, 0]
        v["normal"][:, :3] = np.round(normal[used] * [mirror, 1, 1] * 127)
        t = tris[:, order].astype("<u2")
        out += [bytes([len(name)]), name.encode(), struct.pack("<I", len(v)), v.tobytes(), struct.pack("<I", t.size), t.tobytes()]
    path.write_bytes(b"".join(out))
    print(f"gloves: {len(used)} vertices each, {path.stat().st_size} bytes")


def add_player(body, man, player, off_body, to_bind, arm):
    pos = SCALE * (player.pos + CENTRE)
    weights = player_weights(man, player, pos, to_bind, arm)
    x, y = np.abs(player.pos[:, 0] + CENTRE[0]), player.pos[:, 1]
    skin = player.saturation > 0.18
    # Off with his head, and the hand that held nothing.
    off = off_body | (y > 0.685) | (skin & (y > 0.5)) | ((x > ARM_X) & (y < 0.145) & (y > -0.2))
    tris = player.tris[~off[player.tris].any(1)]
    low = ((y < ARMPIT) & (y > 0))[tris].any(1)
    outside = beyond_shirt(player.pos[:, 0] + CENTRE[0], y)[tris]
    tris = tris[~(low & (outside.any(1) != outside.all(1)))]
    piece = player.pieces(tris)
    tris = tris[np.bincount(piece[np.unique(tris)])[piece[tris[:, 0]]] > 300]

    ty, tx = y[tris].mean(1), x[tris].mean(1)
    sleeveless = (tx > 0.17) & (ty > 0.08) & (ty < 0.5) & (np.ptp(player.colour[tris].mean(1), axis=1) > 0.15)
    shirt = ~sleeveless & (ty > 0.032)
    shoes = ty < -0.845

    # The sleeves came pitted.
    sleeve = np.zeros(player.points, bool)
    sleeve[player.point[(x > 0.15) & (y > 0.33) & (y < 0.6)]] = True
    at = np.zeros((player.points, 3))
    at[player.point] = pos
    at[sleeve] = player.smoothed(at, 5)[sleeve]
    pos = at[player.point]
    corners = player.point[player.tris]
    face = np.cross(at[corners[:, 1]] - at[corners[:, 0]], at[corners[:, 2]] - at[corners[:, 0]])
    normal = np.zeros_like(at)
    for k in range(3):
        np.add.at(normal, corners[:, k], face)
    normal /= np.linalg.norm(normal, axis=1, keepdims=True).clip(1e-12)
    normal = np.where(sleeve[player.point][:, None], normal[player.point], player.normal)

    # The arms stay bound as he was modelled, hanging; the rest goes to the
    # man's own bind pose.
    still = to_bind.copy()
    still[arm] = np.eye(4)
    weights = weights[player.point]
    pos = moved(still, weights, pos)

    side = len(player.image)
    image = np.full_like(player.image, GREY)
    for part, each in ((shirt, False), (sleeveless, True)):
        where = texels(player.uv, tris[part], side, 3)
        image[where] = player.image[where]
        dyed(image, where, each)
    where = texels(player.uv, tris[shoes], side, 3)
    image[where] = player.image[where]
    uv = body.tile(image, (0, 0), 512)(player.uv)
    for part, code in ((shirt, SUIT), (sleeveless, ARM), (shoes, AS_IS)):
        body.add(pos, normal, uv, weights, code, tris[part])


def add_man(body, man):
    """His head, his trousers, and his trunk just inside the shirt, so the
    open neck and the armpits show cloth."""
    pos, normal, part = man.verts["pos"].astype(float), man.verts["normal"] / 127, man.verts["part"]
    uv = man.verts["uv"] / 65535
    y = pos[:, 1]
    path = Path(bpy.app.tempdir) / "man.png"
    path.write_bytes(man.png)
    image = pixels(bpy.data.images.load(str(path)))
    within = lambda sel: man.tris[sel[man.tris].all(1)]

    head = man.mostly("Head", "neck_01")
    for code, corner, side in ((BODY, (0, 512), 512), (AS_IS, (512, 256), 128)):
        tris = within(head & (part == code))
        lo, size = uv[tris].min((0, 1)), np.ptp(uv[tris].reshape(-1, 2), axis=0).max()
        n = len(image)
        a, b = (lo * n).astype(int), int(np.ceil(size * n)) + 1
        crop = image[a[1] : a[1] + b, a[0] : a[0] + b]
        b = min(crop.shape[:2])
        place = body.tile(crop[:b, :b], corner, side)
        body.add(pos, normal, place((uv * n - a) / b), man.weights, code, tris)

    plain = lambda corner: np.tile((np.array(corner) + 8) / ATLAS, (len(pos), 1))
    body.atlas[700:716, 700:716] = [0.12, 0.08, 0.06]
    body.add(pos, normal, plain((700, 700)), man.weights, AS_IS, within(head & (part == HAIR_COLOUR)))
    flat = plain((740, 740))
    trunk = man.mostly("spine_01", "spine_02", "spine_03", "clavicle_l", "clavicle_r", "neck_01") & (part == BODY) & (y > 0.56)
    body.add(pos - normal * 0.010, normal, flat, man.weights, BODY, within(trunk))
    legs = man.mostly("pelvis", "spine_01", "thigh_l", "thigh_r", "calf_l", "calf_r", "foot_l", "foot_r") & (part == BODY) & (y > 0.035) & (y < 0.6)
    # Cloth stands off the leg, and lies flat under the shirt's hem.
    loose = 0.011 * ((0.53 - y) / 0.08).clip(0, 1)
    body.add(pos + normal * loose[:, None], normal, flat, man.weights, BODY, within(legs))


def add_helmet(body, man, helmet):
    pos = helmet.pos * 0.1 + man.at("Head") + [0, 0.054, 0.0108]
    tris = helmet.tris
    colour = helmet.colour[tris].mean(1)
    shell = (helmet.pos[tris][:, :, 1].mean(1) > 0.2) | ((colour[:, 2] > colour[:, 0] * 1.25) & (colour[:, 2] > 0.12))
    side = len(helmet.image)
    image = np.full_like(helmet.image, GREY)
    where = texels(helmet.uv, tris[~shell], side, 3)
    image[where] = helmet.image[where]
    where = texels(helmet.uv, tris[shell], side, 1)
    # The maker's mark is painted on: the shell is one colour.
    image[where] = GREY
    uv = body.tile(image, (512, 0), 256)(helmet.uv)
    weights = body.rigid(man.joint["Head"], len(pos))
    body.add(pos, helmet.normal, uv, weights, HAIR_COLOUR, tris[shell])
    body.add(pos, helmet.normal, uv, weights, AS_IS, tris[~shell])


def add_pads(body, man, pads):
    uv = body.tile(pads.image, (768, 0), 256)(pads.uv)
    middle = (pads.pos[:, 0].min() + pads.pos[:, 0].max()) / 2
    left = pads.pos[pads.tris][:, :, 0].mean(1) > middle
    for name, tris in (("_l", pads.tris[left]), ("_r", pads.tris[~left])):
        mine = pads.pos[np.unique(tris)]
        foot = [(mine[:, 0].min() + mine[:, 0].max()) / 2, mine[:, 1].min(), 0]
        ankle, knee = man.at("foot" + name), man.at("calf" + name)
        up = (knee - ankle) / np.linalg.norm(knee - ankle)
        across = np.cross(up, [0, 0, 1])
        across /= np.linalg.norm(across)
        frame = np.stack([across, up, np.cross(across, up)])
        pos = (pads.pos - foot) * 0.1784 @ frame + ankle - up * 0.0162 + frame[2] * 0.0162
        body.add(pos, pads.normal @ frame, uv, body.rigid(man.joint["calf" + name], len(pos)), AS_IS, tris)


def main():
    figures, models, gloves = map(Path, sys.argv[sys.argv.index("--") + 1 :])
    man = Man(figures)
    player = Model(models / "cricket-player-character.glb")
    hand, pos, normal, off_body = glove_of(player)
    write_gloves(gloves, player, hand, pos, normal)

    off_body = mend_shirt(player, off_body)
    to_bind, arm = player_joints(man)
    body = Body(len(man.parent))
    add_player(body, man, player, off_body, to_bind, arm)
    add_man(body, man)
    add_helmet(body, man, Model(models / "cricket-helmet.glb", keep=0.25))
    add_pads(body, man, Model(models / "cricket-pads.glb", keep=0.22))

    inverse_bind = man.inverse_bind.copy()
    inverse_bind[arm] = inverse_bind[arm] @ to_bind[arm]
    verts, tris, image = np.concatenate(body.verts), np.concatenate(body.tris).astype("<u2"), png(body.atlas)
    assert len(verts) < 65536
    out = [man.head, b"\2", man.body, man.stride]
    for rest, m in zip(man.rest, inverse_bind):
        out += [rest, m[:3].astype("<f4").tobytes()]
    out += [struct.pack("<I", len(verts)), verts.tobytes(), struct.pack("<I", tris.size), tris.tobytes(), struct.pack("<I", len(image)), image]
    figures.write_bytes(b"".join(out))
    print(f"batter: {len(verts)} vertices, {len(tris)} triangles, {len(image)} byte texture; {figures.name} {figures.stat().st_size} bytes")


main()
