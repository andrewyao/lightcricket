import assert from "node:assert/strict";
import { test } from "node:test";

import { attitude, Bat, face, GUARD, mul, transpose } from "../../crates/client/phone/motion.js";

const RAD = Math.PI / 180;
const about = {
  x: (d) => [1, 0, 0, 0, Math.cos(d * RAD), -Math.sin(d * RAD), 0, Math.sin(d * RAD), Math.cos(d * RAD)],
  y: (d) => [Math.cos(d * RAD), 0, Math.sin(d * RAD), 0, 1, 0, -Math.sin(d * RAD), 0, Math.cos(d * RAD)],
  z: (d) => [Math.cos(d * RAD), -Math.sin(d * RAD), 0, Math.sin(d * RAD), Math.cos(d * RAD), 0, 0, 0, 1],
};
const near = (a, b, what) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < 1e-6, `${what}: ${a.map((n) => n.toFixed(2))} is not ${b}`));

// The phone at guard for a bowler this many degrees round the compass, and
// then with the bat turned by `turn` in the game's axes.
const earth = (round) => mul(about.z(-round), [1, 0, 0, 0, 0, -1, 0, 1, 0]);
const phone = (round, turn = about.x(0), grip = about.x(0)) => mul(mul(earth(round), mul(turn, GUARD)), grip);

function guarded(round, grip) {
  const bat = new Bat();
  assert.equal(bat.moved(phone(round, undefined, grip), 0, 0).bat, null);
  const at = bat.moved(phone(round, undefined, grip), 0, 800);
  assert.equal(at.guard, true);
  return { bat, at: at.bat };
}

test("the browser's angles turn the phone the way they say", () => {
  near(attitude(0, 0, 0), about.x(0), "flat on a table");
  near(attitude(0, 90, 0), [1, 0, 0, 0, 0, -1, 0, 1, 0], "standing up");
  near(attitude(90, 0, 0), [0, -1, 0, 1, 0, 0, 0, 0, 1], "turned left");
  // Upside down with the screen to the north: a bat at guard.
  near(attitude(0, -90, 0), phone(0), "upside down");
});

test("guard is the bat upright, whichever way the batter stands and grips", () => {
  for (const round of [0, 75, 180, 290]) {
    for (const grip of [about.x(0), about.x(15), mul(about.z(12), about.x(-10))]) near(guarded(round, grip).at, GUARD, `${round}`);
  }
});

test("a swing turns the bat the same way wherever the bowler is", () => {
  for (const round of [0, 130, 250]) {
    const { bat } = guarded(round);
    // Through the line and up, the toe goes toward the bowler.
    const drive = bat.moved(phone(round, about.x(60)), 300, 900).bat;
    assert.ok(drive[7] < -0.8, `${drive[7]}`);
    near(drive, mul(about.x(60), GUARD), "a drive");
    assert.ok(Math.abs(face(drive).right) < 1e-6 && Math.abs(face(drive).up - 60) < 1e-6, JSON.stringify(face(drive)));
    const open = bat.moved(phone(round, about.y(-25)), 300, 1000).bat;
    assert.ok(Math.abs(face(open).right - 25) < 1e-6, JSON.stringify(face(open)));
  }
});

test("only a still bat held upright takes guard", () => {
  const bat = new Bat();
  for (let t = 0; t < 2000; t += 100) assert.equal(bat.moved(phone(0), 40, t).guard, false, "shaky");
  for (let t = 2000; t < 4000; t += 100) assert.equal(bat.moved(phone(0, about.x(50)), 0, t).guard, false, "raised");
  assert.equal(bat.moved(phone(0), 0, 4000).guard, false);
  assert.equal(bat.moved(phone(0), 0, 4600).guard, false);
  assert.equal(bat.moved(phone(0), 0, 4700).guard, true);
  assert.equal(bat.moved(phone(0), 0, 6000).guard, false, "once, until it moves off");
});

test("a later guard puts drift right, but not a batter who has turned away", () => {
  const { bat } = guarded(0);
  const again = (round, t) => {
    bat.moved(phone(round), 200, t);
    bat.moved(phone(round), 0, t + 10);
    return bat.moved(phone(round), 0, t + 800);
  };
  assert.equal(again(12, 1000).guard, true);
  near(bat.moved(phone(12), 0, 1900).bat, GUARD, "drift");
  assert.equal(again(80, 3000).guard, false);
  bat.reset();
  assert.equal(again(80, 5000).guard, true);
  near(transpose(transpose(GUARD)), GUARD, "itself");
});
