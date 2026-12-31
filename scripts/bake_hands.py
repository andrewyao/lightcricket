#!/usr/bin/env python3
"""Adds the umpire's hands to figures.bin: standing with the fingers open, and
with one finger pointing. Every other clip holds a fist.

    python3 scripts/bake_hands.py crates/art/assets/figures.bin

They go in the slots lightrender keeps for whole-body acts, which come all
three or not at all: `Act::Talk` has the hands open and `Act::Reach` points;
`Act::Dance` is a copy of the first. Run again, it replaces them.
"""

import math
import struct
import sys
from pathlib import Path

OPEN, POINT = "Idle_Talking_Loop", "Interact"
ACTS = {"Dance_Loop": OPEN, OPEN: OPEN, POINT: POINT}
# Degrees a raised arm turns about its own length for its palm to face ahead: shared down the arm, so that no one joint wrings the skin.
PALM_TURN = 145
ARM = ("upperarm", "lowerarm", "hand")
FINGERS = ("index", "middle", "ring", "pinky", "thumb")


def turned(q, degrees):
    """`q`, first turned about the joint's own +Y."""
    x, y, z, w = q
    s, c = math.sin(math.radians(degrees) / 2), math.cos(math.radians(degrees) / 2)
    return (x * c - z * s, y * c + w * s, z * c + x * s, w * c - y * s)


def main(path):
    data = path.read_bytes()
    at = 0

    def take(n):
        nonlocal at
        at += n
        assert at <= len(data), "truncated"
        return data[at - n : at]

    def get(form):
        return struct.unpack("<" + form, take(struct.calcsize("<" + form)))

    assert take(4) == b"LSFG" and get("I")[0] == 4, "not a version 4 LSFG file"
    joints = get("H")[0]
    names, rests = [], []
    for _ in range(joints):
        names.append(take(get("B")[0]).decode())
        take(1)
        rests.append(get("7f"))
    before = data[:at]
    kept, idle = [], None
    for _ in range(get("B")[0]):
        start = at
        name = take(get("B")[0]).decode()
        take(8)
        samples = get("H")[0]
        moves = take(joints)
        turns = get(f"{samples * joints * 4}h")
        places = [get(f"{3 * (samples if m else 1)}f")[:3] for m in moves]
        if name == "Idle_Loop":
            idle = turns[: joints * 4], places
        if name not in ACTS:
            kept.append(data[start:at])
    after = data[at:]
    assert idle, "no Idle_Loop"

    def clip(name, pose):
        out = struct.pack("<B", len(name)) + name.encode()
        out += struct.pack("<ffH", 1.0, 0.0, 2) + bytes(joints)
        turns = []
        for j, joint in enumerate(names):
            finger, side = joint.split("_")[0], joint[-1]
            # Straight, as it was modelled.
            straight = finger in FINGERS if pose == OPEN else finger == "index"
            turn = rests[j][:4] if straight else [q / 32767 for q in idle[0][4 * j : 4 * j + 4]]
            # Both go up open; only the right points.
            if finger in ARM and (pose == OPEN or side == "r"):
                turn = turned(turn, PALM_TURN / len(ARM) * (-1 if side == "l" else 1))
            turns += [round(q * 32767) for q in turn]
        out += struct.pack(f"<{len(turns)}h", *turns) * 2
        return out + b"".join(struct.pack("<3f", *p) for p in idle[1])

    kept += [clip(name, pose) for name, pose in ACTS.items()]
    path.write_bytes(before + struct.pack("<B", len(kept)) + b"".join(kept) + after)
    print(f"{path}: {len(data)} to {path.stat().st_size} bytes, {len(kept)} clips")


main(Path(sys.argv[1]))
