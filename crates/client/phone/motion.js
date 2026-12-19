// The phone as a bat: which way it points, measured from taking guard.
// The screen is the bat's face and the top end its toe.
//
// Angles come from the browser's deviceorientation event: they turn the
// phone's own axes (x right, y to the top end, z out of the screen) into
// the earth's (z up). The game's axes are x right, y up, and -z toward the
// bowler. Matrices are nine numbers, row by row.

const RAD = Math.PI / 180;

export const mul = (a, b) =>
  a.map((_, i) => {
    const r = i - (i % 3), c = i % 3;
    return a[r] * b[c] + a[r + 1] * b[c + 3] + a[r + 2] * b[c + 6];
  });
export const transpose = (m) => [m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]];

/// The phone's axes in the earth's, from the browser's three angles.
export function attitude(alpha, beta, gamma) {
  const [ca, sa] = [Math.cos(alpha * RAD), Math.sin(alpha * RAD)];
  const [cb, sb] = [Math.cos(beta * RAD), Math.sin(beta * RAD)];
  const [cg, sg] = [Math.cos(gamma * RAD), Math.sin(gamma * RAD)];
  return mul(mul([ca, -sa, 0, sa, ca, 0, 0, 0, 1], [1, 0, 0, 0, cb, -sb, 0, sb, cb]), [cg, 0, sg, 0, 1, 0, -sg, 0, cg]);
}

/// A bat at guard: the toe down and the face to the bowler.
export const GUARD = [1, 0, 0, 0, -1, 0, 0, 0, -1];

/// How near upright the bat is held at guard: the cosine of 30 degrees.
const UPRIGHT = 0.866;
/// Turning slower than this, in degrees a second, is holding still.
const STILL = 20;
/// Turning faster than this is moving off again.
const MOVED = 60;
/// How long to hold still, in milliseconds.
const HOLD = 700;
/// A later guard facing farther round than this, in degrees, is not one:
/// the sense of direction drifts slowly, so it is the batter who turned.
const DRIFT = 35;

export const held = (phone) => -phone[7] >= UPRIGHT;

/// Follows the phone, and takes guard whenever it is held still, upright.
export class Bat {
  constructor() {
    this.reset();
  }

  /// Forgets guard, so that the next may face any way.
  reset() {
    this.earth = null;
    this.since = null;
    this.settled = false;
  }

  /// Moves to `phone`, turning at `rate` degrees a second, at `now`
  /// milliseconds. `bat` is the bat in the game's axes, or null before the
  /// first guard; `guard` is true as one is taken.
  moved(phone, rate, now) {
    if (rate > MOVED) this.settled = false;
    if (this.settled || rate > STILL || !held(phone)) this.since = null;
    else this.since ??= now;
    const guard = this.since !== null && now - this.since >= HOLD && this.guard(phone);
    return { guard, bat: this.earth && mul(mul(this.earth, phone), this.grip) };
  }

  guard(phone) {
    this.since = null;
    this.settled = true;
    const far = Math.hypot(phone[2], phone[5]);
    const [x, y] = [phone[2] / far, phone[5] / far];
    if (this.earth) {
      const now = mul(this.earth, [x, 0, 0, y, 0, 0, 0, 0, 0]);
      if (-now[6] < Math.cos(DRIFT * RAD)) return false;
    }
    // The earth's axes into the game's: the face looks to the bowler.
    this.earth = [y, -x, 0, 0, 0, 1, -x, -y, 0];
    // And the rest of how it is gripped, put right.
    this.grip = mul(transpose(mul(this.earth, phone)), GUARD);
    return true;
  }
}

/// Where the face looks, in degrees: round to the right of the bowler, and
/// up.
export function face(bat) {
  const [x, y, z] = [bat[2], bat[5], bat[8]];
  return { right: Math.atan2(x, -z) / RAD, up: Math.asin(Math.max(-1, Math.min(1, y))) / RAD };
}
