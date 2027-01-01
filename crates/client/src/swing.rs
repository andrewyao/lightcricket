//! Each stroke, played by the whole batter: the bat's path from guard
//! through the backlift, the ball and the follow-through, and the body
//! under it: the stride or the step back and across, the hips and chest
//! turning, the lean over the ball, the knee down for a sweep. Keys are a
//! right-hander's, about an unmoved stance (see `game::stance`), and
//! placed in the world for the batter who plays them.

use glam::{Quat, Vec3};

use game::shot::{self, Shot, Stroke};
use game::stance::Stance;

use crate::kit::{BatPose, TOE};

/// One moment of the bat: its grip, and the way it points to the toe.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Key {
    grip: Vec3,
    along: Vec3,
}

const fn key(grip: [f32; 3], along: [f32; 3]) -> Key {
    Key {
        grip: Vec3::from_array(grip),
        along: Vec3::from_array(along),
    }
}

/// Waiting for the ball: the hands at the waist, the bat back from middle
/// stump and carrying on down from the bottom arm, its toe a little out to the
/// off side.
pub const GUARD_GRIP: Vec3 = Vec3::new(0.11, 0.85, 0.94);
pub const GUARD_ALONG: Vec3 = Vec3::new(-0.2, -0.815, -0.46);
const GUARD: Key = Key {
    grip: GUARD_GRIP,
    along: GUARD_ALONG,
};
/// The way a raised bat's face looks, near enough: open to the off side, as
/// the wrists cock, so that from behind it is the ridged back that shows.
const RAISED_FACE: Vec3 = Vec3::new(-0.65, -0.35, 0.65);

/// Seconds the bat takes to come down from ready to the ball, given time.
const DOWNSWING: f32 = 0.4;

/// From the grip to the bat's middle, where it meets the ball.
const MIDDLE: f32 = 0.6;

/// Ready to strike: the hands by the back hip and the bat lifted behind, its
/// toe still below them, as the bowler gathers to bowl, so a press only brings
/// it down.
const READY: Key = key([0.01, 0.92, 0.75], [-0.36, -0.17, -0.917]);
/// The same in first person, the hands further forward to be seen.
const READY_WITHIN: Key = key([0.05, 0.93, 0.94], [-0.36, -0.17, -0.917]);
/// Seconds before the release the lift begins, and ends.
const LIFT: (f32, f32) = (-0.9, -0.3);

/// What lifts the bat while the ball comes.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub enum Backlift {
    /// The batter, as the bowler gathers.
    #[default]
    Timed,
    /// The player: from 0 on the ground to 1 ready to strike.
    Held(f32),
}

impl Backlift {
    /// How far up the bat is at `t`, 0 to 1.
    pub fn at(self, t: f32) -> f32 {
        match self {
            Backlift::Timed => {
                let (from, to) = LIFT;
                smooth((t - from) / (to - from))
            }
            Backlift::Held(lift) => lift,
        }
    }

    /// The bat before it is swung.
    fn bat(self, guard: Key, ready: Key, t: f32) -> Key {
        // Tapping at the crease while the bowler runs in.
        if self == Backlift::Timed && t < LIFT.0 {
            let tap = (t * 5.0).sin().max(0.0) * 0.06;
            return Key {
                grip: guard.grip + Vec3::Y * tap,
                along: guard.along,
            };
        }
        mix(guard, ready, self.at(t))
    }
}

/// `through` in first person.
fn through_within(stroke: Stroke) -> Vec3 {
    match stroke {
        Stroke::StraightDrive => Vec3::new(-0.08, -0.86, 0.51),
        Stroke::OffDrive => Vec3::new(-0.17, -0.86, 0.49),
        Stroke::CoverDrive => Vec3::new(-0.30, -0.86, 0.42),
        Stroke::OnDrive => Vec3::new(0.06, -0.86, 0.51),
        Stroke::Flick => Vec3::new(0.16, -0.84, 0.52),
        Stroke::SquareDrive => Vec3::new(-0.6, -0.7, 0.38),
        Stroke::SquareCut => Vec3::new(-0.88, -0.45, 0.15),
        Stroke::Pull => Vec3::new(-0.42, -0.18, 0.89),
        Stroke::Hook => Vec3::new(-0.72, 0.13, 0.68),
        Stroke::Sweep => Vec3::new(0.05, -0.45, 0.89),
    }
}

/// The wrists lead, the blade trailing behind. For a cross-bat stroke
/// the blade comes round from outside off instead of dropping vertically.
fn approach(stroke: Stroke, contact: Key, (from, share): (Vec3, f32)) -> Key {
    match stroke {
        Stroke::Pull => key([-0.06, 1.26, 1.24], [-0.95, 0.25, 0.2]),
        Stroke::Hook => key([-0.06, 1.44, 1.23], [-0.9, 0.43, 0.16]),
        Stroke::SquareCut => key([-0.23, 1.36, 0.94], [-0.52, 0.24, -0.82]),
        Stroke::Sweep => key([-0.05, 0.77, 1.38], [-0.9, -0.24, 0.35]),
        _ => Key {
            grip: from.lerp(contact.grip, share),
            along: Vec3::new(-0.36, -0.32, -0.88),
        },
    }
}

/// Where the bat goes after the ball, as a right-hander's: through it with both
/// arms long, then up. The hands finish high and clear of the front shoulder,
/// so that the top arm can run straight on into its hand and neither arm goes
/// through the body or the helmet.
fn follow(stroke: Stroke) -> (Key, Key) {
    match stroke {
        Stroke::Pull => (
            key([0.67, 1.08, 1.47], [0.88, 0.12, 0.45]),
            key([0.73, 1.29, 1.15], [0.3, 0.19, 0.08]),
        ),
        Stroke::Hook => (
            key([0.67, 1.41, 1.47], [0.88, 0.12, 0.45]),
            key([0.73, 1.52, 1.15], [0.3, 0.19, 0.08]),
        ),
        Stroke::Sweep => (
            key([0.44, 0.85, 1.21], [0.88, -0.17, 0.44]),
            key([0.72, 0.98, 1.18], [0.58, 0.7, 0.41]),
        ),
        Stroke::SquareCut => (
            key([-0.13, 1.19, 1.56], [-0.69, -0.05, 0.72]),
            key([0.3, 1.72, 1.38], [0.04, 1.1, 0.29]),
        ),
        Stroke::SquareDrive => (
            key([-0.06, 1.25, 1.62], [-0.47, 0.08, 0.88]),
            key([0.63, 1.48, 1.2], [0.46, 0.73, 0.51]),
        ),
        Stroke::Flick => (
            key([0.27, 1.25, 1.65], [0.01, 0.23, 0.97]),
            key([0.55, 1.78, 1.23], [0.06, 0.92, 0.5]),
        ),
        Stroke::OffDrive | Stroke::CoverDrive => (
            key([0.07, 1.22, 1.63], [0.01, 0.23, 0.97]),
            key([0.63, 1.63, 1.08], [0.52, 0.8, -0.16]),
        ),
        Stroke::StraightDrive | Stroke::OnDrive => (
            key([0.12, 1.24, 1.65], [0.01, 0.23, 0.97]),
            key([0.66, 1.67, 1.25], [0.28, 0.68, 0.5]),
        ),
    }
}

/// The same in first person, kept in front of the eyes.
fn follow_within(stroke: Stroke) -> (Key, Key) {
    match stroke {
        Stroke::Pull | Stroke::Hook => {
            let h = if stroke == Stroke::Hook { 1.42 } else { 1.19 };
            (
                key([0.42, h, 1.26], [0.88, 0.12, 0.45]),
                key([0.51, h + 0.05, 1.21], [0.54, 0.38, -0.76]),
            )
        }
        Stroke::Sweep => (
            key([0.40, 0.67, 1.23], [0.88, -0.17, 0.44]),
            key([0.46, 0.89, 1.15], [0.56, 0.46, -0.69]),
        ),
        Stroke::SquareCut => (
            key([-0.07, 1.12, 1.21], [-0.69, -0.05, 0.72]),
            key([0.06, 1.37, 1.24], [0.35, 0.87, 0.32]),
        ),
        Stroke::SquareDrive => (
            key([-0.05, 1.05, 1.25], [-0.47, 0.08, 0.88]),
            key([0.25, 1.35, 1.29], [0.28, 0.96, -0.18]),
        ),
        _ => (
            key([0.10, 1.02, 1.31], [0.01, 0.23, 0.97]),
            // Finish outside the helmet, leaving room for the top elbow.
            if matches!(stroke, Stroke::OffDrive | Stroke::CoverDrive) {
                key([0.38, 1.42, 1.35], [0.52, 0.8, -0.32])
            } else {
                key([0.18, 1.42, 1.35], [0.14, 0.92, -0.36])
            },
        ),
    }
}

/// The batter's body at one moment, as a right-hander's about the
/// stance: each foot moved from where it stood, how far the hips have
/// travelled over them, and how the hips and chest are turned, leant and
/// lowered (see `lightrender::figure::Reach`).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Body {
    pub front: Vec3,
    pub back: Vec3,
    pub shift: Vec3,
    pub hips: f32,
    pub twist: f32,
    pub lean: f32,
    pub crouch: f32,
    /// How far the bat is lifted behind, 0 to 1: the bottom elbow goes out to
    /// the side with it.
    pub raised: f32,
}

impl Body {
    const fn new(front: [f32; 3], back: [f32; 3], shift: [f32; 3], turn: [f32; 4]) -> Body {
        let [hips, twist, lean, crouch] = turn;
        Body {
            front: Vec3::from_array(front),
            back: Vec3::from_array(back),
            shift: Vec3::from_array(shift),
            hips,
            twist,
            lean,
            crouch,
            raised: 0.0,
        }
    }

    fn mix(self, b: Body, t: f32) -> Body {
        let f = |x: f32, y: f32| x + (y - x) * t;
        Body {
            front: self.front.lerp(b.front, t),
            back: self.back.lerp(b.back, t),
            shift: self.shift.lerp(b.shift, t),
            hips: f(self.hips, b.hips),
            twist: f(self.twist, b.twist),
            lean: f(self.lean, b.lean),
            crouch: f(self.crouch, b.crouch),
            raised: f(self.raised, b.raised),
        }
    }
}

/// Side-on at the crease, bent forward from the waist over soft knees.
pub const STANCE: Body = Body::new(
    [0.0, 0.0, -0.007],
    [-0.218, 0.0, -0.031],
    [0.037, 0.0, -0.018],
    [0.0, 0.5, 0.45, 0.012],
);
/// As the ball is bowled: a small step back and across, weight on the
/// balls of the feet.
const TRIGGER: Body = Body::new(
    [-0.04, 0.0, 0.0],
    [-0.27, 0.0, -0.05],
    [-0.04, 0.0, -0.02],
    [0.0, 0.5, 0.5, 0.012],
);
/// The stance in first person, whose eyes are at `Stance::eyes`: the
/// chest opened to the bowler, to keep the sleeves out of sight.
pub const LOOKING: Body = Body::new(
    [0.0; 3],
    [-0.21, 0.0, 0.0],
    [0.0; 3],
    [0.0, 1.1, 0.35, 0.25],
);

/// How the batter waits: the bat, the stance, and the trigger movement.
struct Waits {
    guard: Key,
    ready: Key,
    /// Where a drive's hands come down from, and how far of the way to the
    /// ball they are as the wrists let the blade go.
    drive: (Vec3, f32),
    follow: fn(Stroke) -> (Key, Key),
    face: Vec3,
    stance: Body,
    trigger: Body,
    /// The body, and the way the bat points, as it meets the ball.
    contact: fn(Stroke) -> Body,
    through: fn(Stroke) -> Vec3,
    /// How much more a drive's knees bend, and its chest leans, for a ball at
    /// the feet than for one at the waist.
    low: [f32; 2],
    /// The same off the back foot, for each metre below the best height.
    lower: [f32; 2],
}

/// Seen from outside.
const OUTSIDE: Waits = Waits {
    guard: GUARD,
    ready: READY,
    // By the back hip, so that the bottom arm and the bat come through as one.
    drive: (Vec3::new(-0.18, 0.83, 0.8), 0.5),
    follow,
    face: RAISED_FACE,
    stance: STANCE,
    trigger: TRIGGER,
    contact: at_contact,
    through,
    low: [0.05, 0.35],
    lower: [0.3, 1.0],
};
/// Seen by the batter, with the bat held forward.
const WITHIN: Waits = Waits {
    guard: key([0.13, 0.78, 1.12], [-0.11, -0.97, 0.2]),
    ready: READY_WITHIN,
    drive: (Vec3::new(-0.18, 1.08, 1.1), 0.57),
    follow: follow_within,
    face: Vec3::Z,
    stance: LOOKING,
    trigger: Body {
        lean: 0.42,
        crouch: 0.21,
        ..TRIGGER
    },
    contact: at_contact_within,
    through: through_within,
    // The chest and the eyes go together: these stay as they are.
    low: [0.1, 0.0],
    lower: [0.0, 0.0],
};

impl Waits {
    /// The body while the ball comes: in the stance, then the trigger
    /// movement as the bowler gathers.
    fn body(&self, t: f32) -> Body {
        self.stance.mix(self.trigger, Backlift::Timed.at(t))
    }

    /// The way the face looks with the bat at `bat`, `lift` of the way up
    /// from guard: turned by the time it is ready to look down.
    fn facing(&self, bat: Key, lift: f32) -> Vec3 {
        let face = square(self.face, self.guard);
        let turn = roll(
            carry(self.guard, self.ready, face),
            square(RAISED_FACE, self.ready),
            self.ready,
        );
        rolled(carry(self.guard, bat, face), bat, turn * lift)
    }
}

/// The body as the bat meets the ball, seen from outside. A drive stays
/// side-on, the front shoulder leading and the feet to leg of the ball, so
/// that the hands swing free of the body.
fn at_contact(stroke: Stroke) -> Body {
    // A long stride beside the ball's line, the head over the front knee.
    let drive = |across: f32, reach: f32, hips: f32, twist: f32| {
        Body::new(
            [across, 0.0, reach],
            [-0.17, 0.0, 0.1],
            [across * 0.7 + 0.03, 0.0, reach * 0.84],
            [hips, twist, 0.5, 0.2],
        )
    };
    match stroke {
        Stroke::StraightDrive => drive(0.15, 0.66, 0.65, 0.12),
        Stroke::OffDrive => drive(0.07, 0.64, 0.6, 0.12),
        Stroke::CoverDrive => drive(-0.07, 0.56, 0.5, 0.12),
        Stroke::OnDrive => drive(0.27, 0.6, 0.8, 0.15),
        Stroke::Flick => drive(0.48, 0.42, 0.95, 0.25),
        Stroke::SquareDrive => drive(-0.24, 0.38, 0.4, 0.3),
        // Back and across, inside the line, then turning on the back foot
        // with the arms out in front.
        Stroke::Pull => Body::new(
            [0.02, 0.0, -0.02],
            [-0.52, 0.0, -0.2],
            [-0.23, 0.0, -0.22],
            [0.95, 1.35, 0.36, 0.14],
        ),
        Stroke::Hook => Body::new(
            [0.0, 0.0, -0.06],
            [-0.52, 0.0, -0.22],
            [-0.28, 0.0, -0.22],
            [0.95, 1.35, 0.05, 0.1],
        ),
        // Down on the back knee, the arms reaching out for the ball.
        Stroke::Sweep => Body::new(
            [-0.24, 0.0, 0.5],
            [-0.24, 0.0, -0.24],
            [0.02, -0.15, 0.2],
            [0.75, 1.0, 0.68, 0.6],
        ),
        Stroke::SquareCut => at_contact_within(stroke),
    }
}

/// How the bat points as it meets the ball, seen from outside: a drive's
/// hands are nearly over the ball, not trailing behind it.
fn through(stroke: Stroke) -> Vec3 {
    match stroke {
        Stroke::StraightDrive => Vec3::new(-0.10, -0.96, 0.2),
        Stroke::OffDrive => Vec3::new(-0.17, -0.95, 0.2),
        Stroke::CoverDrive => Vec3::new(-0.28, -0.93, 0.2),
        Stroke::OnDrive => Vec3::new(0.02, -0.96, 0.2),
        Stroke::Flick => Vec3::new(0.12, -0.94, 0.3),
        Stroke::Sweep => Vec3::new(-0.28, -0.42, 0.86),
        _ => through_within(stroke),
    }
}

/// `at_contact` in first person, where the body also moves the eyes.
fn at_contact_within(stroke: Stroke) -> Body {
    // A stride down the pitch, `across` toward the ball's line, the head
    // over the bent front knee.
    let drive = |across: f32, reach: f32, hips: f32, twist: f32| {
        Body::new(
            [across, 0.0, reach],
            [-0.23, 0.0, 0.09],
            [across * 0.72 - 0.04, 0.0, reach * 0.86],
            [hips + 0.34, twist + 0.19, 0.72, 0.38],
        )
    };
    match stroke {
        Stroke::StraightDrive => drive(-0.03, 0.5, 0.1, 0.75),
        Stroke::OffDrive => drive(-0.13, 0.48, 0.05, 0.8),
        Stroke::CoverDrive => drive(-0.28, 0.42, 0.0, 0.85),
        Stroke::OnDrive => drive(0.12, 0.45, 0.3, 0.7),
        Stroke::Flick => drive(0.22, 0.32, 0.45, 0.65),
        Stroke::SquareDrive => drive(-0.42, 0.3, 0.0, 0.8),
        // Back and across to off, weight back, the arms reaching out.
        Stroke::SquareCut => Body::new(
            [-0.1, 0.0, 0.03],
            [-0.38, 0.0, -0.12],
            [-0.2, 0.0, -0.05],
            [0.05, 1.2, 0.3, 0.08],
        ),
        // Back and across, then pivoting, the front leg swung round to leg.
        Stroke::Pull => Body::new(
            [0.25, 0.0, -0.05],
            [-0.40, 0.0, -0.18],
            [-0.08, 0.0, -0.1],
            [1.1, 1.45, 0.25, 0.15],
        ),
        Stroke::Hook => Body::new(
            [0.2, 0.0, -0.1],
            [-0.40, 0.0, -0.2],
            [-0.1, 0.0, -0.18],
            [1.0, 1.45, 0.05, 0.1],
        ),
        // A long stride, the back knee down to the turf, head over the
        // front knee.
        Stroke::Sweep => Body::new(
            [0.05, 0.0, 0.55],
            [-0.19, 0.0, -0.2],
            [0.02, -0.15, 0.32],
            [0.45, 1.0, 0.7, 0.6],
        ),
    }
}

/// And as the swing finishes: the chest opened toward where it went.
fn at_finish(stroke: Stroke, c: Body) -> Body {
    let (hips, twist, lean) = match stroke {
        Stroke::Pull | Stroke::Hook => (1.3, 1.5, c.lean),
        Stroke::Sweep => (0.9, 1.5, c.lean),
        Stroke::SquareCut => (0.1, 1.15, 0.35),
        _ => (c.hips + 0.25, c.twist + 0.24, 0.32),
    };
    Body {
        hips,
        twist,
        lean,
        crouch: if stroke == Stroke::Sweep {
            c.crouch
        } else {
            c.crouch.min(0.12)
        },
        ..c
    }
}

/// Where the bat's middle passes as it comes through: the middle of
/// the line it sweeps.
pub fn sweet(stroke: Stroke) -> Vec3 {
    let spec = stroke.spec();
    let m = spec.bat[1];
    Vec3::new(m.x, m.y, spec.contact_z)
}

/// How far down the bat a ball at `point` is met, the bat pointing
/// `through`: its middle, or nearer the toe where that would be in the turf.
fn meets(point: Vec3, through: Vec3) -> f32 {
    let room = (point.y - 0.03).max(0.0) / (-through.y).max(0.01);
    MIDDLE.max(TOE - room)
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(a: Key, b: Key, t: f32) -> Key {
    Key {
        grip: a.grip.lerp(b.grip, t),
        along: a.along.lerp(b.along, t).normalize_or(b.along),
    }
}

/// `k` carried along by the hips' travel.
fn moved(k: Key, by: Vec3) -> Key {
    Key {
        grip: k.grip + by,
        ..k
    }
}

/// A cubic through each pair of keys. Both segments at a knot use the
/// same velocity in metres per second, even on a shortened downswing.
/// Normalize the blade direction only after evaluating the curve.
fn curve<const N: usize>(keys: [(f32, Key); N], t: f32) -> Key {
    let i = keys.partition_point(|&(time, _)| time < t).clamp(1, N - 1);
    let dt = keys[i].0 - keys[i - 1].0;
    let u = ((t - keys[i - 1].0) / dt).clamp(0.0, 1.0);
    let sample = |value: fn(Key) -> Vec3, blade: bool| {
        let at = |j: usize| value(keys[j].1);
        let speed = |j: usize| {
            if j == 0 || j == N - 1 || keys[j].1 == keys[j + 1].1 || keys[j].1 == keys[j - 1].1 {
                Vec3::ZERO
            } else {
                let velocity = (at(j + 1) - at(j - 1)) / (keys[j + 1].0 - keys[j - 1].0);
                // The hands lead, then the wrists release fastest through
                // impact. Use the tangent to the blade's rotation sphere.
                if blade && keys[j].0 == 0.0 {
                    velocity.reject_from_normalized(at(j)) * 2.7
                } else {
                    velocity
                }
            }
        };
        at(i - 1).lerp(at(i), smooth(u))
            + (speed(i - 1) * (1.0 - u) - speed(i) * u) * (u * (1.0 - u) * dt)
    };
    Key {
        grip: sample(|k| k.grip, false),
        along: sample(|k| k.along.normalize(), true).normalize(),
    }
}

/// Carry the hitting face around with the blade, including when the toe
/// points straight down the pitch. Projecting a fixed face there flips it.
fn carry(from: Key, to: Key, face: Vec3) -> Vec3 {
    Quat::from_rotation_arc(from.along.normalize(), to.along.normalize()) * face
}

/// `face` as near as a face can look on a bat held at `k`.
fn square(face: Vec3, k: Key) -> Vec3 {
    face.reject_from(k.along).normalize()
}

/// How far the wrists roll about the handle, in radians, to turn the face
/// `from` one way `to` another on a bat held at `k`.
fn roll(from: Vec3, to: Vec3, k: Key) -> f32 {
    from.cross(to).dot(k.along.normalize()).atan2(from.dot(to))
}

/// `face` with the wrists rolled `turn` radians about the handle.
fn rolled(face: Vec3, k: Key, turn: f32) -> Vec3 {
    Quat::from_axis_angle(k.along.normalize(), turn) * face
}

/// Lift the moving foot and plant it before the shoulders unwind.
fn stride(from: Body, to: Body, u: f32) -> Body {
    let mut b = from.mix(to, smooth(u));
    let step = |a: Vec3, z: Vec3| {
        let v = smooth(u / 0.77);
        a.lerp(z, v) + Vec3::Y * (a.distance(z) * 0.16).min(0.08) * (4.0 * v * (1.0 - v))
    };
    b.front = step(from.front, to.front);
    b.back = step(from.back, to.back);
    b.hips = from.hips + (to.hips - from.hips) * smooth((u - 0.3) / 0.7);
    b.twist = from.twist + (to.twist - from.twist) * smooth((u - 0.45) / 0.55);
    b
}

/// The bat, as in `play`.
pub fn bat(
    stance: &Stance,
    shot: Option<(Shot, Stroke)>,
    met: Option<(Vec3, f32)>,
    backlift: Backlift,
    t: f32,
) -> BatPose {
    play(stance, shot, met, backlift, t).0
}

/// The bat and the body `t` seconds after the ball was bowled, for a
/// batter at `stance` who played `shot` (if yet) as `stroke`, meeting the
/// ball at `met`: a point in the world, and when. The bat comes down to
/// meet it then, however early in the window the press came; a miss
/// swings through when the press would have met it. The feet move from
/// the press, landing just before the ball. `backlift` says where the bat
/// comes down from. The body is a right-hander's
/// about the stance, as `Body` says.
pub fn play(
    stance: &Stance,
    shot: Option<(Shot, Stroke)>,
    met: Option<(Vec3, f32)>,
    backlift: Backlift,
    t: f32,
) -> (BatPose, Body) {
    played(&OUTSIDE, stance, shot, met, backlift, t)
}

/// `play` as the batter sees it, for `people::batter_within`.
pub fn play_within(
    stance: &Stance,
    shot: Option<(Shot, Stroke)>,
    met: Option<(Vec3, f32)>,
    backlift: Backlift,
    t: f32,
) -> (BatPose, Body) {
    played(&WITHIN, stance, shot, met, backlift, t)
}

fn played(
    waits: &Waits,
    stance: &Stance,
    shot: Option<(Shot, Stroke)>,
    met: Option<(Vec3, f32)>,
    backlift: Backlift,
    t: f32,
) -> (BatPose, Body) {
    let guard = waits.guard;
    let waiting = |t: f32| waits.body(t);
    let idle = |t: f32| backlift.bat(guard, waits.ready, t);
    let facing = |t: f32| waits.facing(idle(t), backlift.at(t));
    let (mut lifted_at, mut down) = (t, 0.0);
    let (local, mut body, face_way) = match shot {
        None => (idle(t), waiting(t), facing(t)),
        Some((shot, stroke)) => {
            let lead = shot::lead(stroke);
            let point = met.map_or(sweet(stroke), |(p, _)| stance.local(p));
            // When the bat is down at the ball, and when it set off: in
            // good time, unless the press came too late for that.
            let at = met.map_or(shot.pressed + lead, |(_, at)| at);
            let off = (at - DOWNSWING.max(lead))
                .max(shot.pressed)
                .min(at - shot::QUICKEST);
            // Reach out to a wide ball with both arms and blade, keeping
            // the grip closer to the body than the point of contact.
            let line = point.x - sweet(stroke).x;
            let through = ((waits.through)(stroke) + Vec3::X * line * 1.3).normalize();
            let contact = Key {
                grip: point - through * meets(point, through),
                along: through,
            };
            let mut hit = (waits.contact)(stroke);
            // Over a low ball the chest leans, more than the knees bend, and
            // the batter stays taller on a rising one. The back knee stays
            // down through a sweep.
            if stroke != Stroke::Sweep && hit.front.z > 0.2 {
                let low = 1.0 - smooth((point.y - 0.16) / 0.65);
                hit.crouch -= waits.low[0] * (1.0 - low);
                hit.lean += waits.low[1] * low;
            } else if stroke != Stroke::Sweep {
                let low = (sweet(stroke).y - point.y).max(0.0);
                hit.crouch += waits.lower[0] * low;
                hit.lean += waits.lower[1] * low;
            }
            let done = if shot.soft {
                hit
            } else {
                at_finish(stroke, (waits.contact)(stroke))
            };
            let (extension, high) = (waits.follow)(stroke);
            let extension = moved(extension, hit.shift);
            let (extension, high) = if shot.soft {
                let block = mix(contact, extension, 0.24);
                (block, block)
            } else {
                (extension, moved(high, done.shift))
            };
            let step = shot.pressed.min(at - shot::QUICKEST);
            let s = t - at;
            let body = if t < step {
                waiting(t)
            } else if s < 0.0 {
                stride(waiting(step), hit, (t - step) / (at - step))
            } else if s < 0.42 {
                hit.mix(done, smooth(s / 0.42))
            } else {
                stride(done, waits.stance, (s - 0.92) / 0.74)
            };
            let start = idle(off);
            let load = approach(stroke, contact, waits.drive);
            let release = -((at - off) * 0.40).min(0.105);
            let extend = if shot.soft { 0.06 } else { 0.10 };
            let mut bat = if t < off {
                idle(t)
            } else if s < 0.92 {
                curve(
                    [
                        (off - at, start),
                        (release, load),
                        (0.0, contact),
                        (extend, extension),
                        (0.42, high),
                    ],
                    s,
                )
            } else {
                // Down past the body, wherever it has got to by then.
                let home = stride(done, waits.stance, (1.26 - 0.92) / 0.74).shift;
                let down = if stroke == Stroke::Sweep && !shot.soft {
                    // Up off the knee, the hands come in to the body first.
                    key([0.25, 0.8, 1.27], [0.88, -0.1, 0.45])
                } else {
                    moved(extension, home - hit.shift)
                };
                curve([(0.92, high), (1.26, down), (1.66, guard)], s)
            };
            // As the blade passes vertical its toe must still clear the
            // turf. Let the high hands drop the last few inches late.
            if s < 0.0 && s >= release && through.y < -0.8 {
                let u = (s - release) / -release;
                bat.grip.y += 0.13 * (4.0 * u * (1.0 - u)).powi(2);
            }
            // Square up before impact, then let the wrists roll over.
            let yaw = stroke.spec().yaw * 0.65;
            let face = Vec3::new(yaw.sin(), 0.0, yaw.cos())
                .reject_from_normalized(through)
                .normalize();
            let lifted = facing(off);
            let loaded = carry(contact, load, face);
            let out = carry(contact, extension, face);
            let face = if t < off {
                facing(t)
            } else if s < release {
                let turn = roll(carry(start, load, lifted), loaded, load);
                let u = smooth((t - off) / (at + release - off));
                rolled(carry(start, bat, lifted), bat, turn * u)
            } else if s < extend {
                carry(contact, bat, face)
            } else if s < 1.26 {
                carry(extension, bat, out)
            } else {
                // One way round throughout: the face can be nearly opposite.
                let home = waits.facing(guard, 0.0);
                let turn = roll(carry(extension, guard, out), home, guard);
                rolled(
                    carry(extension, bat, out),
                    bat,
                    turn * smooth((s - 1.26) / 0.4),
                )
            };
            // The elbow comes in to the bat's line as the hands lead it down.
            down = smooth((t - off) / (at + release - off));
            lifted_at = t.min(off);
            (bat, body, face)
        }
    };
    body.raised = backlift.at(lifted_at) * (1.0 - down);
    let pose = BatPose {
        grip: stance.place(local.grip),
        along: stance.hand.mirror(local.along),
        face: stance.hand.mirror(face_way),
    };
    (pose, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use game::shot::Key as Press;
    use game::stance::Hand;

    #[test]
    fn the_bats_middle_meets_the_ball_where_and_when_it_was_struck() {
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for stroke in Stroke::ALL {
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Press::Right,
                    soft: false,
                    pressed: 0.3,
                };
                let lead = shot::lead(stroke);
                let met = stance.place(Vec3::new(-0.05, 0.4, 1.9));
                let pose = bat(
                    &stance,
                    Some((shot, stroke)),
                    Some((met, 0.3 + lead)),
                    Backlift::Timed,
                    0.3 + lead,
                );
                let middle = pose.grip + pose.along.normalize() * MIDDLE;
                assert!(
                    middle.distance(met) < 1e-3,
                    "{hand:?} {stroke:?}: {middle} vs {met}"
                );
            }
        }
    }

    #[test]
    fn the_blade_keeps_moving_smoothly_through_impact() {
        let stance = Stance::new(Hand::Right);
        for stroke in Stroke::ALL {
            for soft in [false, true] {
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    pressed: 0.,
                    key: Press::Right,
                    soft,
                };
                let at = shot::lead(stroke);
                let middle = |t| {
                    let p = bat(&stance, Some((shot, stroke)), None, Backlift::Timed, t);
                    p.grip + p.along.normalize() * MIDDLE
                };
                let dt = 0.0001;
                let before = (middle(at) - middle(at - dt)) / dt;
                let after = (middle(at + dt) - middle(at)) / dt;
                assert!(
                    before.length() > 1.0 && before.distance(after) < 0.5,
                    "{stroke:?} soft={soft}: {before} to {after}"
                );
            }
        }
    }

    #[test]
    fn the_feet_lift_then_plant_before_contact() {
        let stance = Stance::new(Hand::Right);
        let shot = Shot {
            how: game::shot::Manner::FULL,
            pressed: 0.,
            key: Press::Right,
            soft: false,
        };
        for stroke in Stroke::ALL {
            let body = |u| {
                play(
                    &stance,
                    Some((shot, stroke)),
                    None,
                    Backlift::Timed,
                    shot::lead(stroke) * u,
                )
                .1
            };
            let mid = body(0.4);
            assert!(mid.front.y.max(mid.back.y) > 0.02, "{stroke:?}");
            let planted = body(0.8);
            assert_eq!(planted.front, body(1.0).front);
            assert_eq!(planted.back, body(1.0).back);
        }
    }

    #[test]
    fn the_bat_waits_pointing_down_and_out_to_off_then_lifts() {
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let early = bat(&stance, None, None, Backlift::Timed, -2.0);
            let [grip, toe] = [0.0, TOE].map(|u| early.grip + early.along * u);
            assert!((0.4..0.7).contains(&(grip.y - toe.y)), "down: {toe}");
            // Hands by middle stump, the toe a little to off of it.
            let off = |p: Vec3| -p.x * hand.side();
            assert!(off(grip).abs() < 0.15, "by middle stump: {grip}");
            assert!(
                (0.15..0.35).contains(&(off(toe) - off(grip))),
                "{grip} {toe}"
            );
            assert!(toe.z < grip.z, "not out toward the bowler: {toe}");
            let ready = bat(&stance, None, None, Backlift::Timed, 0.0);
            let out = -ready.along.x * TOE * hand.side();
            assert!((0.15..0.35).contains(&out), "and still, when ready: {out}");
            assert!(
                (early.along.y + 0.3..0.0).contains(&ready.along.y),
                "lifted by the release, and still pointing down"
            );
            assert!(ready.grip.y > early.grip.y + 0.03);
        }
    }

    #[test]
    fn an_early_press_waits_to_meet_the_ball_when_it_arrives() {
        let stance = Stance::new(Hand::Right);
        let shot = Shot {
            how: game::shot::Manner::FULL,
            key: Press::Right,
            soft: false,
            pressed: 0.1,
        };
        let stroke = Stroke::StraightDrive;
        let met = stance.place(Vec3::new(-0.05, 0.4, 1.9));
        let at = 0.6;
        let pose = |t| {
            bat(
                &stance,
                Some((shot, stroke)),
                Some((met, at)),
                Backlift::Timed,
                t,
            )
        };
        assert_eq!(
            pose(0.15),
            bat(&stance, None, None, Backlift::Timed, 0.15),
            "still ready"
        );
        let middle = |p: BatPose| p.grip + p.along.normalize() * MIDDLE;
        assert!(middle(pose(at)).distance(met) < 1e-3, "down on the ball");
    }

    #[test]
    fn a_press_only_brings_the_bat_down() {
        let stance = Stance::new(Hand::Right);
        let shot = Shot {
            how: game::shot::Manner::FULL,
            key: Press::Right,
            soft: false,
            pressed: 0.3,
        };
        let stroke = Stroke::StraightDrive;
        let lead = shot::lead(stroke);
        let mut last = f32::INFINITY;
        for k in 0..=10 {
            let t = 0.3 + lead * k as f32 / 10.0;
            let toe = bat(&stance, Some((shot, stroke)), None, Backlift::Timed, t);
            let toe = (toe.grip + toe.along * TOE).y;
            assert!(toe <= last + 0.03, "the toe only falls: {toe} after {last}");
            last = toe;
        }
    }

    #[test]
    fn a_full_pull_holds_the_bat_where_the_batter_would() {
        let stance = Stance::new(Hand::Right);
        assert_eq!(
            bat(&stance, None, None, Backlift::Held(1.0), -2.0),
            bat(&stance, None, None, Backlift::Timed, 0.0)
        );
        let up = |lift| bat(&stance, None, None, Backlift::Held(lift), 0.0).grip.y;
        assert!(up(0.0) < up(0.5) && up(0.5) < up(1.0));
    }

    #[test]
    fn a_bat_barely_lifted_still_comes_down_on_the_ball_clear_of_the_turf() {
        let stance = Stance::new(Hand::Right);
        let shot = Shot {
            how: game::shot::Manner::FULL,
            key: Press::Right,
            soft: false,
            pressed: 0.1,
        };
        for stroke in Stroke::ALL {
            let at = 0.1 + shot::lead(stroke);
            let met = stance.place(sweet(stroke));
            let pose = |lift, t| {
                let met = Some((met, at));
                bat(&stance, Some((shot, stroke)), met, Backlift::Held(lift), t)
            };
            let toe = |p: BatPose| (p.grip + p.along.normalize() * TOE).y;
            for lift in [0.0, 1.0 / 3.0, 0.7] {
                let p = pose(lift, at);
                let middle = p.grip + p.along.normalize() * MIDDLE;
                assert!(middle.distance(met) < 1e-3, "{stroke:?} {lift}");
                let lowest = |lift| {
                    (0..=60)
                        .map(|k| toe(pose(lift, 0.1 + (at - 0.1) * k as f32 / 60.0)))
                        .fold(f32::INFINITY, f32::min)
                };
                let floor = lowest(1.0).min(toe(pose(lift, 0.1)));
                assert!(
                    lowest(lift) > floor - 0.02,
                    "{stroke:?} {lift}: {} under {floor}",
                    lowest(lift)
                );
            }
        }
    }

    /// Degrees between the ways two vectors point.
    fn apart(a: Vec3, b: Vec3) -> f32 {
        a.angle_between(b).to_degrees()
    }

    #[test]
    fn a_raised_bat_shows_its_back_to_whoever_is_behind() {
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for (waits, from) in [(&OUTSIDE, -3.5), (&WITHIN, LIFT.1)] {
                let mut t = from;
                while t < 0.6 {
                    let (bat, _) = played(waits, &stance, None, None, Backlift::Timed, t);
                    // From the camera behind, a little above.
                    let seen = bat.face.dot(Vec3::new(0.0, 0.4, -0.9));
                    assert!(seen < -0.1, "{hand:?} {} at {t}", bat.face);
                    let off = -bat.face.x * hand.side();
                    assert!(off > 0.6, "{hand:?} {} at {t}", bat.face);
                    t += 0.05;
                }
            }
        }
    }

    #[test]
    fn the_face_turns_smoothly_to_meet_the_ball_and_back() {
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for (waits, stroke) in [&OUTSIDE, &WITHIN]
                .into_iter()
                .flat_map(|w| Stroke::ALL.map(|s| (w, s)))
            {
                // Pressed in good time, and as late as can be.
                for (pressed, soft) in [(0.0, false), (0.0, true), (0.5, false)] {
                    let shot = Shot {
                        how: game::shot::Manner::FULL,
                        key: Press::Right,
                        soft,
                        pressed,
                    };
                    let at = 0.5 + shot::QUICKEST;
                    let met = Some((stance.place(sweet(stroke)), at));
                    let pose = |t| {
                        let shot = Some((shot, stroke));
                        played(waits, &stance, shot, met, Backlift::Timed, t).0
                    };
                    let why = format!("{hand:?} {stroke:?} {pressed} soft={soft}");
                    let hit = pose(at);
                    assert!(hit.face.dot(hit.along).abs() < 1e-3, "{why}: not square");
                    // To the bowler's side, and square to where the ball goes.
                    let yaw = stroke.spec().yaw * 0.65;
                    let to = hand.mirror(Vec3::new(yaw.sin(), 0.0, yaw.cos()));
                    let to = to.reject_from(hit.along);
                    assert!(hit.face.z > 0.0, "{why}: {} at the ball", hit.face);
                    assert!(apart(hit.face, to) < 1.0, "{why}: {}", hit.face);
                    // Half a turn at the most, eased over the time there is.
                    let swing = (at - pressed).min(DOWNSWING);
                    let most = |time: f32| 1.6 * 180.0 / time;
                    let down = most(swing - (swing * 0.4).min(0.105));
                    let dt = 1.0 / 480.0;
                    let mut last = pose(0.0);
                    for k in 1..=(2.4 / dt) as i32 {
                        let t = k as f32 * dt;
                        let now = pose(t);
                        // How fast the wrists roll, over the blade's own turn.
                        let kept =
                            Quat::from_rotation_arc(last.along.normalize(), now.along.normalize())
                                * last.face;
                        let roll = apart(kept, now.face) / dt;
                        let most = if t < at { down } else { most(0.4) };
                        assert!(roll < most, "{why}: rolls {roll} deg/s at {:.3}", t - at);
                        last = now;
                    }
                    let guard = played(waits, &stance, None, None, Backlift::Timed, -2.0).0;
                    assert!(apart(last.face, guard.face) < 1.0, "{why}: not home");
                }
            }
        }
    }
}
