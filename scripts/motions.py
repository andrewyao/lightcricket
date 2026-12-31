"""The players' movements that no clip has: keyed in Blender on a rig with their
measurements, and written out as the tables `motion.rs` plays.

    blender -b -P scripts/motions.py -- new      # the .blend, from the keys here
    blender -b crates/art/motions.blend -P scripts/motions.py -- write

`new` lays the actions out from KEYS and saves crates/art/motions.blend. From
there they can be changed by hand in Blender: pose the yellow controls, one
action for each movement, and `write` again. `new` would undo that.

The rig faces -Y, as people do in Blender. In the tables, and in KEYS, x is to
the figure's left, y up and z ahead, as in the game.
"""

import math
import sys
from pathlib import Path

import bpy
from mathutils import Euler, Matrix, Vector

ROOT = Path(__file__).resolve().parent.parent
BLEND = ROOT / "crates/art/motions.blend"
TABLE = ROOT / "crates/client/src/motion_tables.rs"
FPS = 60
# The frame that is a movement's moment: when the ball is let go.
ZERO = 100

# The men as they stand in the game, in metres.
HIPS, CHEST, SHOULDER = 0.90, 1.27, Vector((0.17, 1.41, 0.0))
UPPER, FORE = 0.25, 0.246
THIGH, SHIN, ANKLE = 0.42, 0.465, 0.086
HIP = 0.09
ARM, LEG = UPPER + FORE, THIGH + SHIN

# When; where the hips are (across, sunk by, ahead); the turn of the hips, then
# of the chest on them, and its lean, in degrees; each wrist from its shoulder in
# arm's lengths; and each ankle, in metres, from below where the hips began.
KEYS = {
    "THROW": [
        (-0.50, (0.00, 0.00, 0.00), (0, 0, 4), (-0.10, -0.35, 0.45), (0.10, -0.35, 0.45), (0.14, 0.00, 0.05), (-0.14, 0.00, -0.05)),
        (-0.35, (-0.02, 0.07, -0.10), (-42, -18, -4), (0.02, -0.12, 0.78), (-0.30, -0.45, -0.40), (0.10, 0.16, 0.16), (-0.12, 0.00, -0.24)),
        (-0.20, (0.00, 0.09, 0.04), (-46, -36, -10), (0.08, 0.16, 0.95), (-0.50, 0.14, -0.62), (0.10, 0.00, 0.52), (-0.14, 0.00, -0.26)),
        (-0.10, (0.00, 0.10, 0.18), (-8, -38, -6), (0.36, -0.04, 0.74), (-0.62, 0.42, -0.34), (0.10, 0.00, 0.54), (-0.14, 0.04, -0.24)),
        (0.00, (0.01, 0.07, 0.30), (16, 4, 10), (0.40, -0.45, 0.25), (-0.30, 0.90, 0.28), (0.10, 0.00, 0.54), (-0.15, 0.09, -0.18)),
        (0.13, (0.02, 0.08, 0.41), (28, 20, 28), (0.32, -0.62, -0.05), (0.15, 0.08, 0.92), (0.10, 0.00, 0.54), (-0.16, 0.17, -0.02)),
        (0.32, (0.02, 0.11, 0.50), (30, 20, 34), (0.26, -0.72, -0.18), (0.48, -0.66, 0.36), (0.10, 0.00, 0.54), (-0.17, 0.14, 0.42)),
        (0.55, (0.00, 0.07, 0.60), (12, 8, 20), (0.20, -0.85, 0.05), (0.18, -0.82, 0.32), (0.11, 0.00, 0.54), (-0.15, 0.00, 0.74)),
        (0.95, (0.00, -0.04, 0.64), (0, 0, 3), (0.14, -0.94, 0.08), (-0.14, -0.94, 0.08), (0.13, 0.00, 0.58), (-0.13, 0.00, 0.72)),
    ],
    # The bowler's arms and body from release, run through on the clips' legs. The
    # bowling wrist is beyond reach until it is past, to keep the elbow straight.
    "FOLLOW": [
        (0.00, (0.00, 0.00, 0.00), (0, 38, 20), (0.12, -0.7, 0.18), (0.13, 0.80, 1.07), (0.13, 0.00, 0.06), (-0.13, 0.00, -0.06)),
        (0.12, (0.00, 0.00, 0.00), (0, 44, 36), (0.34, -0.66, -0.36), (0.56, -0.26, 1.19), (0.13, 0.00, 0.06), (-0.13, 0.00, -0.06)),
        (0.24, (0.00, 0.00, 0.00), (0, 50, 46), (0.46, -0.34, -0.74), (0.97, -0.84, 0.38), (0.13, 0.00, 0.06), (-0.13, 0.00, -0.06)),
        (0.40, (0.00, 0.00, 0.00), (0, 42, 40), (0.46, -0.36, -0.72), (0.86, -0.86, 0.02), (0.13, 0.00, 0.06), (-0.13, 0.00, -0.06)),
        (0.65, (0.00, 0.00, 0.00), (0, 12, 24), (0.28, -0.76, -0.14), (0.1, -0.8, 0.34), (0.13, 0.00, 0.06), (-0.13, 0.00, -0.06)),
        (0.95, (0.00, 0.00, 0.00), (0, 0, 10), (0.14, -0.9, 0.14), (-0.14, -0.9, 0.14), (0.13, 0.00, 0.06), (-0.13, 0.00, -0.06)),
    ],
    # Hands together in front, the weight going slowly from foot to foot.
    "UMPIRE": [
        (0.0, (0.025, -0.052, 0.00), (3, 0, 3), (-0.27, -0.74, 0.36), (0.27, -0.74, 0.36), (0.12, 0.00, 0.02), (-0.12, 0.00, -0.02)),
        (2.6, (-0.025, -0.052, 0.00), (-3, 0, 5), (-0.27, -0.75, 0.35), (0.27, -0.75, 0.35), (0.12, 0.00, 0.02), (-0.12, 0.00, -0.02)),
        (5.2, (0.025, -0.052, 0.00), (3, 0, 3), (-0.27, -0.74, 0.36), (0.27, -0.74, 0.36), (0.12, 0.00, 0.02), (-0.12, 0.00, -0.02)),
    ],
    # At ease between balls, on one leg more than the other.
    "EASE": [
        (0.0, (0.030, -0.045, 0.00), (5, -2, 2), (0.13, -0.95, 0.06), (-0.16, -0.94, 0.02), (0.13, 0.00, 0.06), (-0.12, 0.00, -0.05)),
        (2.3, (0.012, -0.045, 0.00), (2, 1, 5), (0.15, -0.94, 0.10), (-0.14, -0.94, 0.08), (0.13, 0.00, 0.06), (-0.12, 0.00, -0.05)),
        (4.6, (0.030, -0.045, 0.00), (5, -2, 2), (0.13, -0.95, 0.06), (-0.16, -0.94, 0.02), (0.13, 0.00, 0.06), (-0.12, 0.00, -0.05)),
    ],
}


def out(v):
    """From the game's axes to Blender's."""
    return Vector((v[0], -v[2], v[1]))


def back(v):
    return Vector((v[0], v[2], -v[1]))


def rig():
    data = bpy.data.armatures.new("Player")
    body = bpy.data.objects.new("Player", data)
    bpy.context.collection.objects.link(body)
    bpy.context.view_layer.objects.active = body
    bpy.ops.object.mode_set(mode="EDIT")

    def bone(name, head, tail, parent=None):
        b = data.edit_bones.new(name)
        b.head, b.tail, b.parent = out(head), out(tail), parent and data.edit_bones[parent]
        b.use_connect = False
        return b

    bone("hips", (0, HIPS, 0), (0, HIPS + 0.15, 0))
    bone("chest", (0, HIPS + 0.15, 0), (0, CHEST + 0.14, 0), "hips")
    bone("head", (0, CHEST + 0.14, 0), (0, 1.75, 0), "chest")
    for side, s in (("l", 1), ("r", -1)):
        at = Vector((s * SHOULDER.x, SHOULDER.y, 0))
        elbow, wrist = at - Vector((0, UPPER, 0.01)), at - Vector((0, ARM, 0))
        bone(f"arm_{side}", at, elbow, "chest")
        bone(f"forearm_{side}", elbow, wrist, f"arm_{side}")
        hip = Vector((s * HIP, HIPS, 0))
        knee, ankle = hip - Vector((0, THIGH, -0.02)), Vector((s * HIP, ANKLE, 0))
        bone(f"thigh_{side}", hip, knee, "hips")
        bone(f"shin_{side}", knee, ankle, f"thigh_{side}")
        for part, p in (("hand", wrist), ("foot", ankle)):
            bone(f"{part}_{side}", p, p + Vector((0, 0, 0.12)))
        bone(f"elbow_{side}", at + Vector((s * 0.6, -0.1, -0.3)), at + Vector((s * 0.6, 0, -0.3)), "chest")
        bone(f"knee_{side}", (s * HIP, 0.5, 1.0), (s * HIP, 0.6, 1.0), "hips")
    bpy.ops.object.mode_set(mode="POSE")
    controls = ["hips", "chest", "hand_l", "hand_r", "foot_l", "foot_r"]
    for b in body.pose.bones:
        b.rotation_mode = "ZXY"
        b.color.palette = "THEME09" if b.name in controls else "THEME20"
    for side in "lr":
        for low, goal, pole in (("forearm", "hand", "elbow"), ("shin", "foot", "knee")):
            ik = body.pose.bones[f"{low}_{side}"].constraints.new("IK")
            ik.target = ik.pole_target = body
            ik.subtarget, ik.pole_subtarget = f"{goal}_{side}", f"{pole}_{side}"
            ik.chain_count = 2
            ik.pole_angle = math.radians(-90)
    return body


def lay(body, name, keys):
    """One action, its curves eased by Blender between the keys."""
    action = bpy.data.actions.new(name)
    action.use_fake_user = True
    body.animation_data_create()
    body.animation_data.action = action
    pose = body.pose.bones
    view = bpy.context.view_layer
    for when, (x, sink, z), (hips, twist, lean), left, right, foot_l, foot_r in keys:
        frame = ZERO + when * FPS
        bpy.context.scene.frame_set(round(frame))
        goal = Matrix.Translation(out((x, HIPS - sink, z))) @ Euler((0, 0, math.radians(hips))).to_matrix().to_4x4()
        rest = pose["hips"].bone.matrix_local
        pose["hips"].matrix = goal @ rest.to_quaternion().to_matrix().to_4x4()
        view.update()
        rest = pose["chest"].bone.matrix_local.to_quaternion().to_matrix().to_4x4()
        turn = Euler((0, 0, math.radians(hips + twist))).to_matrix() @ Euler((math.radians(lean), 0, 0)).to_matrix()
        pose["chest"].matrix = Matrix.Translation(pose["chest"].head) @ turn.to_4x4() @ rest
        view.update()
        for side, wrist, ankle in (("l", left, foot_l), ("r", right, foot_r)):
            shoulder = pose[f"arm_{side}"].head
            for part, at in (("hand", shoulder + out(wrist) * ARM), ("foot", out((ankle[0], ankle[1] + ANKLE, ankle[2])))):
                b = pose[f"{part}_{side}"]
                b.matrix = Matrix.Translation(at) @ b.bone.matrix_local.to_quaternion().to_matrix().to_4x4()
        for n in ("hips", "chest"):
            pose[n].keyframe_insert("rotation_euler", frame=frame)
        for n in ("hips", "hand_l", "hand_r", "foot_l", "foot_r"):
            pose[n].keyframe_insert("location", frame=frame)
    for curve in curves(action):
        for k in curve.keyframe_points:
            k.interpolation = "BEZIER"
            k.handle_left_type = k.handle_right_type = "AUTO_CLAMPED"
        curve.update()


def curves(action):
    return [c for layer in action.layers for strip in layer.strips for bag in strip.channelbags for c in bag.fcurves]


def new():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = FPS
    body = rig()
    for name, keys in KEYS.items():
        lay(body, name, keys)
    body.animation_data.action = bpy.data.actions["THROW"]
    bpy.context.scene.frame_start, bpy.context.scene.frame_end = 60, 160
    bpy.ops.wm.save_as_mainfile(filepath=str(BLEND), compress=True)


def yaw_and_lean(turned, rest):
    """How far a bone is turned about the vertical and leant ahead."""
    m = (turned.to_quaternion() @ rest.to_quaternion().inverted()).to_matrix()
    yaw = math.atan2(m[1][0], m[0][0])
    up = Euler((0, 0, -yaw)).to_matrix() @ m.col[2]
    return yaw, math.atan2(-up.y, up.z)


def sample(body):
    pose = body.pose.bones
    hips, chest = pose["hips"], pose["chest"]
    turn, _ = yaw_and_lean(hips.matrix, hips.bone.matrix_local)
    whole, lean = yaw_and_lean(chest.matrix, chest.bone.matrix_local)
    at = back(hips.head)
    row = [at.x, at.z, (HIPS - at.y) / LEG, turn, whole - turn, lean]
    for side in "lr":
        row += (back(pose[f"hand_{side}"].head - pose[f"arm_{side}"].head) / ARM)[:]
    for side in "lr":
        ankle = back(pose[f"foot_{side}"].head)
        row += [ankle.x, ankle.y - ANKLE, ankle.z]
    return row


def write():
    scene, body = bpy.context.scene, bpy.data.objects["Player"]
    text = ["// Written by scripts/motions.py from crates/art/motions.blend: change it there.\n"]
    for name in KEYS:
        action = bpy.data.actions[name]
        body.animation_data.action = action
        body.animation_data.action_slot = action.slots[0]
        first, last = action.frame_range
        # A slow one needs fewer.
        step = 1 if last - first < 120 else 12
        rows, frame = [], first
        while frame <= last + 1e-3:
            scene.frame_set(int(frame), subframe=frame % 1)
            rows.append(sample(body))
            frame += step
        # Some poses fall on 1/pi by chance.
        text.append(f"#[allow(clippy::approx_constant)]\npub const {name}: Track = Track {{\n    from: {(first - ZERO) / FPS:.4f},\n    every: {step / FPS:.6f},\n    frames: &[")
        text += ["        [" + ", ".join(f"{v + 0.0:.3f}" for v in row) + "]," for row in rows]
        text.append("    ],\n};\n")
        print(name, len(rows), "frames")
    TABLE.write_text("\n".join(text).replace("-0.000", "0.000"))


{"new": new, "write": write}[sys.argv[sys.argv.index("--") + 1]]()
