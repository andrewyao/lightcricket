//! Each stroke, played by the whole batter: the bat's path from guard
//! through the backlift, the ball and the follow-through, and the body
//! under it: the stride or the step back and across, the hips and chest
//! turning, the lean over the ball, the knee down for a sweep. Keys are a
//! right-hander's, about an unmoved stance (see `game::stance`), and
//! placed in the world for the batter who plays them.

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;

use game::shot::{self, Shot, Stroke};
use game::stance::Stance;

use crate::kit::BatPose;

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

/// Waiting for the ball: the hands by the front thigh, the bat grounded
/// in front of the toes.
pub const GUARD_GRIP: Vec3 = Vec3::new(0.13, 0.78, 1.12);
const GUARD: Key = Key {
    grip: GUARD_GRIP,
    along: Vec3::new(-0.11, -0.97, 0.2),
};

/// Seconds the bat takes to come down from ready to the ball, given time.
const DOWNSWING: f32 = 0.4;

/// From the grip to the bat's middle, where it meets the ball.
const MIDDLE: f32 = 0.6;

/// Ready to strike: the bat lifted behind, as the bowler gathers to
/// bowl, so a press only brings it down.
const READY: Key = key([0.12, 1.15, 0.85], [-0.25, 0.65, -0.72]);
/// Seconds before the release the lift begins, and ends.
const LIFT: (f32, f32) = (-0.9, -0.3);

/// How the bat points as it meets the ball.
fn through(stroke: Stroke) -> Vec3 {
    match stroke {
        Stroke::StraightDrive => Vec3::new(0.0, -0.93, 0.36),
        Stroke::OffDrive => Vec3::new(-0.08, -0.93, 0.35),
        Stroke::CoverDrive => Vec3::new(-0.18, -0.92, 0.34),
        Stroke::OnDrive => Vec3::new(0.15, -0.92, 0.36),
        Stroke::SquareDrive => Vec3::new(-0.6, -0.7, 0.38),
        Stroke::SquareCut => Vec3::new(-0.8, -0.45, 0.4),
        Stroke::Pull => Vec3::new(-0.9, -0.1, 0.42),
        Stroke::Hook => Vec3::new(-0.85, 0.2, 0.45),
        Stroke::Sweep => Vec3::new(-0.85, -0.45, 0.1),
    }
}

/// Where the swing carries it after.
fn finish(stroke: Stroke) -> Key {
    match stroke {
        // Round past the front of the body and over the leg-side shoulder.
        Stroke::Pull => key([0.6, 1.35, 1.3], [0.5, 0.5, -0.7]),
        Stroke::Hook => key([0.65, 1.5, 1.0], [0.5, 0.6, -0.65]),
        // Low, round to leg, the bat coming up behind.
        Stroke::Sweep => key([0.6, 0.7, 1.2], [0.5, 0.6, -0.6]),
        // The wrists rolled, the bat over the front shoulder.
        Stroke::SquareCut => key([-0.15, 1.3, 1.25], [0.35, 0.7, -0.6]),
        // High, the bat up over the front shoulder.
        _ => key([-0.05, 1.5, 1.4], [0.15, 0.85, -0.5]),
    }
}

/// On the way down, for a stroke across the line: the bat up and out to
/// the side it comes from, clear of the body.
fn approach(stroke: Stroke) -> Option<Key> {
    match stroke {
        Stroke::Pull => Some(key([0.45, 1.55, 1.0], [-0.1, 0.85, -0.5])),
        Stroke::Hook => Some(key([0.4, 1.8, 0.9], [-0.1, 0.9, -0.4])),
        Stroke::SquareCut => Some(key([-0.3, 1.5, 0.9], [-0.3, 0.8, -0.5])),
        // Up and out over the off side, then down and across, low.
        Stroke::Sweep => Some(key([-0.25, 1.2, 1.35], [-0.6, 0.5, -0.2])),
        _ => None,
    }
}

/// Just after the ball: the bat carried on through, out in front, before
/// it comes round to the finish.
fn follow(stroke: Stroke) -> Key {
    match stroke {
        Stroke::Pull => key([0.3, 1.2, 1.55], [0.3, 0.15, 0.94]),
        Stroke::Hook => key([0.35, 1.45, 1.5], [0.3, 0.3, 0.9]),
        Stroke::Sweep => key([0.5, 0.4, 1.7], [0.7, 0.0, 0.7]),
        Stroke::SquareDrive => key([-0.4, 1.0, 1.6], [-0.3, 0.3, 0.9]),
        Stroke::SquareCut => key([-0.55, 1.0, 1.45], [-0.6, 0.2, 0.75]),
        _ => key([0.0, 1.25, 1.65], [0.1, 0.35, 0.93]),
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
        }
    }
}

/// Side-on at the crease, the chest opened toward the bowler, bent over
/// the bat, knees flexed.
pub const STANCE: Body = Body::new([0.0; 3], [0.0; 3], [0.0; 3], [0.0, 1.1, 0.35, 0.25]);
/// As the ball is bowled: a small step back and across, weight on the
/// balls of the feet.
const TRIGGER: Body = Body::new(
    [-0.04, 0.0, 0.0],
    [-0.08, 0.0, -0.05],
    [-0.04, 0.0, -0.02],
    [0.0, 1.05, 0.38, 0.27],
);

/// The body as the bat meets the ball.
fn at_contact(stroke: Stroke) -> Body {
    // A stride down the pitch, `across` toward the ball's line, the head
    // over the bent front knee.
    let drive = |across: f32, reach: f32, hips: f32, twist: f32| {
        Body::new(
            [across, 0.0, reach],
            [0.0, 0.0, 0.05],
            [across * 0.45, 0.0, reach * 0.55],
            [hips, twist, 0.55, 0.3],
        )
    };
    match stroke {
        Stroke::StraightDrive => drive(-0.03, 0.5, 0.1, 0.75),
        Stroke::OffDrive => drive(-0.13, 0.48, 0.05, 0.8),
        Stroke::CoverDrive => drive(-0.28, 0.42, 0.0, 0.85),
        Stroke::OnDrive => drive(0.12, 0.45, 0.3, 0.7),
        Stroke::SquareDrive => drive(-0.42, 0.3, 0.0, 0.8),
        // Back and across to off, weight back, the arms reaching out.
        Stroke::SquareCut => Body::new(
            [-0.1, 0.0, 0.03],
            [-0.38, 0.0, -0.12],
            [-0.2, 0.0, -0.05],
            [0.0, 0.85, 0.3, 0.15],
        ),
        // Back and across, then pivoting, the front leg swung round to leg.
        Stroke::Pull => Body::new(
            [0.25, 0.0, -0.05],
            [-0.3, 0.0, -0.18],
            [-0.08, 0.0, -0.1],
            [0.6, 0.9, 0.25, 0.15],
        ),
        Stroke::Hook => Body::new(
            [0.2, 0.0, -0.1],
            [-0.25, 0.0, -0.2],
            [-0.1, 0.0, -0.12],
            [0.7, 0.9, 0.05, 0.1],
        ),
        // A long stride, the back knee down to the turf, head over the
        // front knee.
        Stroke::Sweep => Body::new(
            [0.05, 0.0, 0.55],
            [0.0, 0.0, -0.2],
            [0.02, -0.15, 0.25],
            [0.2, 0.8, 0.7, 0.6],
        ),
    }
}

/// And as the swing finishes: the chest opened toward where it went.
fn at_finish(stroke: Stroke) -> Body {
    let c = at_contact(stroke);
    let (hips, twist, lean) = match stroke {
        Stroke::Pull | Stroke::Hook => (0.9, 1.2, c.lean),
        Stroke::Sweep => (0.3, 1.1, c.lean),
        Stroke::SquareCut => (0.05, 0.95, 0.35),
        _ => (c.hips + 0.3, c.twist + 0.3, 0.4),
    };
    Body {
        hips,
        twist,
        lean,
        ..c
    }
}

/// Where the bat's middle passes as it comes through: the middle of
/// the line it sweeps.
fn sweet(stroke: Stroke) -> Vec3 {
    let spec = stroke.spec();
    let m = spec.bat[1];
    Vec3::new(m.x, m.y, spec.contact_z)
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

/// The bat, as in `play`.
pub fn bat(
    stance: &Stance,
    shot: Option<(Shot, Stroke)>,
    met: Option<(Vec3, f32)>,
    t: f32,
) -> BatPose {
    play(stance, shot, met, t).0
}

/// The bat and the body `t` seconds after the ball was bowled, for a
/// batter at `stance` who played `shot` (if yet) as `stroke`, meeting the
/// ball at `met`: a point in the world, and when. The bat comes down to
/// meet it then, however early in the window the press came; a miss
/// swings through when the press would have met it. The feet move from
/// the press, landing just before the ball. The body is a right-hander's
/// about the stance, as `Body` says.
pub fn play(
    stance: &Stance,
    shot: Option<(Shot, Stroke)>,
    met: Option<(Vec3, f32)>,
    t: f32,
) -> (BatPose, Body) {
    let (local, body) = match shot {
        None => (idle(t), waiting(t)),
        Some((shot, stroke)) => {
            let lead = shot::lead(stroke);
            let point = met.map_or(sweet(stroke), |(p, _)| stance.local(p));
            // When the bat is down at the ball, and when it set off: in
            // good time, unless the press came too late for that.
            let at = met.map_or(shot.pressed + lead, |(_, at)| at);
            let off = (at - DOWNSWING.max(lead))
                .max(shot.pressed)
                .min(at - shot::QUICKEST);
            let through = through(stroke).normalize();
            let contact = Key {
                grip: point - through * MIDDLE,
                along: through,
            };
            let (hit, done) = if shot.soft {
                let c = at_contact(stroke);
                (c, c)
            } else {
                (at_contact(stroke), at_finish(stroke))
            };
            let (follow, finish) = if shot.soft {
                let held = mix(contact, follow(stroke), 0.5);
                (held, held)
            } else {
                (
                    moved(follow(stroke), hit.shift),
                    moved(finish(stroke), done.shift),
                )
            };
            // The feet go as the press comes, landing just before the bat
            // meets the ball.
            let step = shot.pressed.min(at - shot::QUICKEST);
            let land = (at - 0.08).max(step + 0.04);
            let s = t - at;
            let body = if t < step {
                waiting(t)
            } else if s < 0.0 {
                waiting(step).mix(hit, smooth((t - step) / (land - step)))
            } else if s < 0.4 {
                hit.mix(done, smooth(s / 0.4))
            } else if s < 1.3 {
                done
            } else {
                done.mix(STANCE, smooth((s - 1.3) / 0.6))
            };
            let bat = if t < off {
                idle(t)
            } else if s < 0.0 {
                // From wherever it waited, gathering speed down into the
                // ball, fastest as it meets it.
                let u = (t - off) / (at - off);
                let e = 1.0 - (u * FRAC_PI_2).cos();
                match approach(stroke) {
                    Some(via) if e < 0.5 => mix(idle(off), via, e * 2.0),
                    Some(via) => mix(via, contact, e * 2.0 - 1.0),
                    // The hands lead down; the wrists stay cocked, the
                    // bat up behind them, and uncock late through the ball.
                    None => {
                        let from = idle(off);
                        Key {
                            grip: from.grip.lerp(contact.grip, e),
                            along: from
                                .along
                                .lerp(contact.along, e.powf(2.5))
                                .normalize_or(contact.along),
                        }
                    }
                }
            } else if s < 0.12 {
                mix(contact, follow, smooth(s / 0.12).sqrt())
            } else if s < 0.4 {
                mix(follow, finish, smooth((s - 0.12) / 0.28))
            } else if s < 1.3 {
                finish
            } else {
                mix(finish, GUARD, smooth((s - 1.3) / 0.6))
            };
            (bat, body)
        }
    };
    let face_way = match shot {
        Some((_, stroke)) => {
            let spec = stroke.spec();
            Vec3::new(spec.yaw.sin(), 0.0, spec.yaw.cos())
        }
        None => Vec3::Z,
    };
    let pose = BatPose {
        grip: stance.place(local.grip),
        along: stance.hand.mirror(local.along),
        face: stance.hand.mirror(face_way),
    };
    (pose, body)
}

/// The body while the ball comes: in the stance, then the trigger
/// movement as the bowler gathers.
fn waiting(t: f32) -> Body {
    let (from, to) = LIFT;
    STANCE.mix(TRIGGER, smooth((t - from) / (to - from)))
}

/// Tapping the bat at the crease while the bowler runs in, then lifting
/// it ready to strike as they gather to bowl.
fn idle(t: f32) -> Key {
    let (from, to) = LIFT;
    if t >= from {
        return mix(GUARD, READY, smooth((t - from) / (to - from)));
    }
    let tap = (t * 5.0).sin().max(0.0) * 0.06;
    Key {
        grip: GUARD.grip + Vec3::Y * tap,
        along: GUARD.along,
    }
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
    fn the_bat_waits_at_the_crease_then_lifts_ready_before_the_release() {
        let stance = Stance::new(Hand::Left);
        let early = bat(&stance, None, None, -2.0);
        assert!(early.grip.x < 0.0, "a left-hander's bat is on their side");
        assert!(
            (early.grip + early.along * 0.7).y < 0.2,
            "grounded in the run-up"
        );
        let ready = bat(&stance, None, None, 0.0);
        assert!(ready.along.y > 0.5, "raised behind by the release");
        assert!(ready.grip.y > early.grip.y + 0.25);
    }

    #[test]
    fn an_early_press_waits_to_meet_the_ball_when_it_arrives() {
        let stance = Stance::new(Hand::Right);
        let shot = Shot {
            key: Press::Right,
            soft: false,
            pressed: 0.1,
        };
        let stroke = Stroke::StraightDrive;
        let met = stance.place(Vec3::new(-0.05, 0.4, 1.9));
        let at = 0.6;
        let pose = |t| bat(&stance, Some((shot, stroke)), Some((met, at)), t);
        assert_eq!(pose(0.15), bat(&stance, None, None, 0.15), "still ready");
        let middle = |p: BatPose| p.grip + p.along.normalize() * MIDDLE;
        assert!(middle(pose(at)).distance(met) < 1e-3, "down on the ball");
    }

    #[test]
    fn a_press_only_brings_the_bat_down() {
        let stance = Stance::new(Hand::Right);
        let shot = Shot {
            key: Press::Right,
            soft: false,
            pressed: 0.3,
        };
        let stroke = Stroke::StraightDrive;
        let lead = shot::lead(stroke);
        let mut last = f32::INFINITY;
        for k in 0..=10 {
            let t = 0.3 + lead * k as f32 / 10.0;
            let toe = bat(&stance, Some((shot, stroke)), None, t);
            let toe = (toe.grip + toe.along * 0.85).y;
            assert!(toe <= last + 0.02, "the toe only falls: {toe} after {last}");
            last = toe;
        }
    }
}
