//! The players and the umpire: where each stands and what each does at a
//! moment of a ball. Bodies come from lightrender at about a metre tall;
//! cricketers are drawn at `SCALE` of that.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Mat3, Quat, Vec2, Vec3};
use lightrender::figure::{
    self, Act, Acting, Character, Cut, Figure, Hands, Joint, Outfit, Paint, Pose, Reach,
};
use lightrender::{Instance, Material, Placed, Shape, scene::along};

use game::batter::Build;
use game::delivery::{Bowler, Delivery, KEEPER_Z, RUNS_IN};
use game::fielding::{Chase, Fielder, Role};
use game::ground::{PITCH, POPPING};
use game::play::{Extra, Outcome, Played};
use game::running::{Aim, End, Throw};
use game::shift;
use game::stance::{ACROSS_STEP, FORWARD_STEP, Hand, Stance};
use game::umpire::Dismissal;

use crate::kit::{BatPose, bat, oriented};
use crate::motion;
use crate::nation::{Sides, Strip};
use crate::spell::Across;
use crate::swing::Body;

pub const SCALE: f32 = 1.85;

const WHITE: [f32; 3] = [0.95, 0.95, 0.92];
const SKINS: [[f32; 3]; 6] = [
    [0.93, 0.76, 0.62],
    [0.78, 0.57, 0.42],
    [0.55, 0.37, 0.25],
    [0.36, 0.23, 0.15],
    [0.88, 0.68, 0.52],
    [0.66, 0.46, 0.32],
];
const HAIRS: [[f32; 3]; 4] = [
    [0.08, 0.06, 0.05],
    [0.3, 0.2, 0.12],
    [0.55, 0.4, 0.25],
    [0.15, 0.1, 0.08],
];

/// How thick arms and legs are, in loose clothes, and how broad the shoulders,
/// next to the body as `scripts/loosen_clothes.py` leaves it.
const LIMBS: f32 = 1.07;
const SHOULDERS: f32 = 0.82;

/// Player `n`, in whites until `dressed` for a side.
fn kit(n: usize) -> Paint {
    Paint {
        skin: SKINS[n % SKINS.len()],
        hair: HAIRS[n % HAIRS.len()],
        top: WHITE,
        bottom: WHITE,
        shoes: [0.92, 0.92, 0.9],
        cut: Cut {
            sleeve: 0.6,
            leg: 2.0,
            waist: 0.075,
            collar: 0.35,
        },
        hairdo: 1,
        // As straight down from the chest as a loose shirt hangs, and not all
        // alike.
        girth: [1.0 + 0.04 * (n % 3) as f32, LIMBS],
        shoulders: SHOULDERS,
        ..Paint::default()
    }
}

/// `f` in `strip`'s colours.
pub fn dressed(mut f: Figure, strip: Strip) -> Figure {
    f.paint.top = strip.shirt;
    f.paint.bottom = strip.trousers;
    if f.character == art::BATTER {
        f.paint.hair = strip.trousers;
    }
    f
}

/// Which batter is drawn, for them to look the same at either end.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// Their place in the order.
    pub place: usize,
    pub build: Build,
}

impl Look {
    /// The first two in, as men.
    pub const OPENERS: [Look; 2] = [
        Look {
            place: 0,
            build: Build::Man,
        },
        Look {
            place: 1,
            build: Build::Man,
        },
    ];
}

/// The hairdo of a batter whose hair is tied back below the helmet. Their body
/// has none of its own.
const TIED: u8 = 2;

/// The batter `look`, padded up.
fn padded(look: Look, feet: Vec3, yaw: f32, pose: Pose) -> Figure {
    // Fives, so that those in together differ in skin.
    let mut f = person(look.place * 5, feet, yaw, pose);
    f.character = art::BATTER;
    // Modelled in its clothes, so hardly thinner than it was made, and
    // painted bare to the sleeve's hem.
    f.paint.girth = [0.9, 0.9];
    f.paint.shoulders = 0.84;
    f.paint.cut = Cut {
        sleeve: -1.0,
        leg: 2.0,
        waist: 0.2,
        collar: 0.0,
    };
    if look.build == Build::Woman {
        f.scale = SCALE * 0.95;
        f.paint.girth = [0.8, 0.78];
        f.paint.shoulders = 0.74;
        f.paint.hairdo = TIED;
    }
    f
}

/// Hair tied back, from under the helmet of a batter who has it. It hangs
/// down whichever way the head is turned.
pub fn tied_hair(out: &mut Vec<Instance>, f: &Figure) {
    if f.character != art::BATTER || f.paint.hairdo != TIED || f.outfit == Outfit::Arms {
        return;
    }
    let Some(head) = figure::joint(f, Joint::Head) else {
        return;
    };
    let (_, turn, neck) = head.to_scale_rotation_translation();
    let back = (turn * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z);
    // Darker with the skin.
    let skin = SKINS.iter().position(|&s| s == f.paint.skin).unwrap_or(0);
    let colour = HAIRS[[2, 1, 0, 0, 1, 3][skin]];
    let mut at = neck + turn * Vec3::new(0.0, 0.035, -0.105);
    for (k, thick) in [0.05, 0.062, 0.06, 0.052, 0.04, 0.024]
        .into_iter()
        .enumerate()
    {
        let out_by = [0.6, 0.35, 0.12, 0.02, 0.0, 0.0][k];
        let next = at + (back * out_by - Vec3::Y).normalize() * 0.052;
        out.push(along(
            Shape::Sphere,
            at + Vec3::Y * 0.012,
            next,
            thick,
            colour,
            Material::Fabric,
        ));
        at = next;
    }
}

/// The hairdo of a woman in the field: the man's body has long hair of its own.
const LONG: u8 = 2;

/// `f`, one of those in the field, as a man or a woman. She is slimmer, and as
/// tall as he is, so that her hands are where his are.
fn built(mut f: Figure, build: Build) -> Figure {
    if build == Build::Woman {
        f.paint.girth = f.paint.girth.map(|g| g * 0.88);
        f.paint.shoulders *= 0.94;
        f.paint.hairdo = LONG;
    }
    f
}

fn person(n: usize, feet: Vec3, yaw: f32, pose: Pose) -> Figure {
    Figure {
        character: Character::Man,
        outfit: Outfit::Bare,
        feet,
        yaw,
        paint: kit(n),
        pose,
        scale: SCALE,
    }
}

/// The yaw that faces from `from` toward `to`.
fn facing_to(from: Vec3, to: Vec3) -> f32 {
    let d = to - from;
    d.x.atan2(d.z)
}

/// How many strides a figure this big takes per metre at `speed`.
fn strides(speed: f32) -> f32 {
    figure::cycles_per_metre(Character::Man, speed) / SCALE
}

/// `figure` with its body as `reach` has it but its arms left to the gait,
/// so its shoulders are where the chest puts them.
fn arms_free(figure: &Figure, reach: Reach) -> Figure {
    Figure {
        pose: Pose {
            hands: Hands::Reach(Reach {
                left: None,
                right: None,
                weight: 1.0,
                ..reach
            }),
            ..figure.pose
        },
        ..*figure
    }
}

/// Arms for `figure` with its wrists at the world's `left` and `right`,
/// its chest turned and leaning as `reach` says.
fn reaching(figure: &Figure, left: Option<Vec3>, right: Option<Vec3>, reach: Reach) -> Hands {
    let free = arms_free(figure, reach);
    let local = |p: Vec3, joints: [Joint; 3]| {
        let at = |j| figure::joint(&free, j).map(|a| Vec3::from(a.translation));
        let [s, e, h] = [at(joints[0])?, at(joints[1])?, at(joints[2])?];
        let arm = s.distance(e) + e.distance(h);
        Some(Quat::from_rotation_y(-figure.yaw) * (p - s) / arm.max(0.05))
    };
    Hands::Reach(Reach {
        left: left.and_then(|p| local(p, [Joint::LeftShoulder, Joint::LeftElbow, Joint::LeftHand])),
        right: right.and_then(|p| {
            local(
                p,
                [Joint::RightShoulder, Joint::RightElbow, Joint::RightHand],
            )
        }),
        ..reach
    })
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How fast `smooth` is changing at `x`.
fn smooth_rate(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    6.0 * x * (1.0 - x)
}

/// The delivery stride's length, in seconds before release.
const STRIDE: f32 = 0.35;
const FOLLOW: f32 = 1.4;

/// The run-up's pace and length, seconds before release.
pub fn run_up(bowler: Bowler) -> (f32, f32) {
    match bowler {
        Bowler::Pace => (6.6, 2.7),
        Bowler::Spin => (3.4, 1.7),
    }
}

/// The bowler of `d`, `t` seconds from release: the run-up, the action, the
/// follow-through. A left-armer is a right-armer in a mirror.
pub fn bowler(d: &Delivery, t: f32) -> Figure {
    let kind = d.bowler;
    let side = d.action.arm.side();
    // The side a right-armer would be running in.
    let line = d.action.lane() * side * RUNS_IN;
    let (v, dur) = run_up(kind);
    let stride_v = v * 0.75;
    let t = t.max(-dur - 0.5);
    // Distance still to run to the crease (+), or run past it (-).
    let (to_go, speed, travelled) = if t <= -STRIDE {
        let left = (-STRIDE - t).min(dur - STRIDE);
        let run = (dur - STRIDE - left) * v;
        (
            STRIDE * stride_v + left * v,
            if t < -dur { 0.0 } else { v },
            run * strides(v),
        )
    } else if t <= 0.0 {
        let s = t + STRIDE;
        let run = (dur - STRIDE) * v * strides(v) + s * stride_v * strides(stride_v);
        (-t * stride_v, stride_v, run)
    } else {
        let s = t.min(FOLLOW);
        let slow = stride_v * (1.0 - s / FOLLOW);
        let past = stride_v * s - 0.5 * stride_v / FOLLOW * s * s;
        let run = (dur - STRIDE) * v * strides(v)
            + STRIDE * stride_v * strides(stride_v)
            + past * strides(stride_v);
        (-past, slow, run)
    };
    let veer = if to_go < 0.0 {
        smooth(-to_go / 6.0) * 1.3 * line.signum()
    } else {
        0.0
    };
    // The quick is taller and releases further in front of the crease.
    let (height, stride_z, lean, dip) = match kind {
        Bowler::Pace => (2.0, 18.92, 0.06, 0.0),
        Bowler::Spin => (SCALE, 19.35, 0.26, 0.17),
    };
    // Over the line, once it is known to be.
    let stride_z = stride_z - d.overstep * smooth((t + 0.2) / 0.15);
    let feet = Vec3::new(line + veer, 0.0, stride_z + to_go);
    let mut f = person(
        1,
        feet,
        PI,
        Pose {
            phase: travelled.rem_euclid(1.0),
            speed,
            clock: t,
            ..Pose::default()
        },
    );
    f.scale = height;
    // Gather side-on, lead with the left arm, then pull it down as the
    // bowling shoulder comes over. The wrist target must allow for the
    // collarbone rising, or the arm folds at the top of the arc.
    let weight = smooth((t + 0.55) / 0.2) * (1.0 - smooth((t - 0.28) / 0.35));
    if weight > 0.0 {
        let plant = smooth((t + 0.24) / 0.17) * (1.0 - smooth((t - 0.055) / 0.19));
        f.pose.speed *= 1.0 - plant;
        // Brace over a fixed left foot while the trailing leg kicks back.
        let front = Vec3::new(line - 0.12, 0.09, stride_z - 0.1);
        let back = feet + Vec3::new(0.16, 0.35 + 0.22 * smooth((t + 0.04) / 0.16), 0.58);
        let leg = leg_length(&f);
        let step = |j, target: Vec3| {
            let at = Vec3::from(figure::joint(&f, j)?.translation);
            Some(Quat::from_rotation_y(-f.yaw) * (target - at) * (plant / leg))
        };
        let turn = smooth((t + 0.23) / 0.37);
        let swing = smooth((t + 0.35) / 0.64);
        let phi = 4.25 - 5.25 * swing - dip * turn;
        let across = smooth(t / 0.24);
        let right = Vec3::new(-0.14 + 0.94 * across, phi.sin(), phi.cos()).normalize() * 1.35;
        let left = Vec3::new(0.18, 1.12, 0.52)
            .lerp(Vec3::new(0.12, -0.69, 0.18), smooth((t + 0.31) / 0.3));
        f.pose.hands = Hands::Reach(Reach {
            left: Some(left),
            right: Some(right),
            right_elbow: Vec3::new(-1.0, 0.0, -0.3),
            twist: -0.88 + 1.55 * turn,
            lean: -0.2 + (lean + 0.2) * smooth((t + 0.15) / 0.16) + 0.52 * smooth(t / 0.22),
            crouch: dip * 0.46 * plant,
            feet: [step(Joint::LeftFoot, front), step(Joint::RightFoot, back)],
            look: Some(0.0),
            weight,
            ..Reach::default()
        });
    }
    // The arm sweeps on across the body and the other flies back.
    let through = smooth((t - 0.03) / 0.12);
    if through > 0.0 {
        let follow = Reach {
            weight: 1.0 - smooth((t - 0.55) / 0.4),
            ..motion::follow_through(t)
        };
        f.pose.hands = between(f.pose.hands, Hands::Reach(follow), through);
    }
    if d.action.arm == Hand::Left {
        mirrored(f)
    } else {
        f
    }
}

/// `f`, facing straight down the pitch, in a mirror along it.
fn mirrored(right: Figure) -> Figure {
    let mut f = right;
    let flip = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
    f.feet = flip(f.feet);
    f.pose.phase = (f.pose.phase + 0.5).rem_euclid(1.0);
    if let Hands::Reach(r) = f.pose.hands {
        f.pose.hands = Hands::Reach(Reach {
            left: r.right.map(flip),
            right: r.left.map(flip),
            left_elbow: flip(r.right_elbow),
            right_elbow: flip(r.left_elbow),
            twist: -r.twist,
            hips: -r.hips,
            feet: [r.feet[1].map(flip), r.feet[0].map(flip)],
            look: r.look.map(|l| -l),
            ..r
        });
        // The body is not quite even: the bowling hand goes where it would.
        let hand = |f: &Figure, j| figure::joint(f, j).map(|a| Vec3::from(a.translation));
        if let (Some(meant), Some(is)) = (hand(&right, Joint::RightHand), hand(&f, Joint::LeftHand))
        {
            f.feet += (flip(meant) - is).with_y(0.0) * r.weight;
        }
    }
    f
}

/// How high a bowler's eyes are as they run, and how far ahead of the middle
/// of their head: clear of their own arms.
const BOWLER_SEES_FROM: Vec3 = Vec3::new(0.0, 1.75, -0.2);

/// Where the eyes of `f`, a bowler at `t`, are. They run level, and go down
/// with the body as it bends to bowl.
pub fn bowlers_eyes(f: &Figure, t: f32) -> Vec3 {
    let level = f.feet + BOWLER_SEES_FROM;
    let Some(head) = figure::joint(f, Joint::Head) else {
        return level;
    };
    let head = Vec3::from(head.translation) + BOWLER_SEES_FROM.with_y(0.1);
    let bent = smooth((t + 0.6) / 0.3) * (1.0 - smooth((t - 0.6) / 0.5));
    level.lerp(head.with_y(head.y.min(level.y)), bent)
}

/// `f`, the bowler of `d`, as they see themselves: the arms alone, and the one
/// they lead with out to the side for them to see past. Once they have bowled
/// there is nothing of them to see.
pub fn bowler_within(f: &mut Figure, d: &Delivery, t: f32) {
    if t > 0.6 {
        f.feet.y = -10.0;
    }
    f.outfit = Outfit::Arms;
    f.paint.shoulders = 1.0;
    if let Hands::Reach(r) = &mut f.pose.hands {
        let out = Vec3::X * 0.45;
        match d.action.arm {
            Hand::Right => r.left = r.left.map(|p| p + out),
            Hand::Left => r.right = r.right.map(|p| p - out),
        }
    }
}

/// Where the ball is before it is bowled: in the bowler's hand, eased onto
/// the release point as it leaves.
pub fn ball_in_hand(d: &Delivery, t: f32) -> Vec3 {
    ball_held_by(&bowler(d, t), d, t)
}

/// The same, with the bowler as `f`.
pub fn ball_held_by(f: &Figure, d: &Delivery, t: f32) -> Vec3 {
    let from = d.ball.pos;
    let (wrist, elbow) = match d.action.arm {
        Hand::Right => (Joint::RightHand, Joint::RightElbow),
        Hand::Left => (Joint::LeftHand, Joint::LeftElbow),
    };
    let at = |j| figure::joint(f, j).map(|a| Vec3::from(a.translation));
    let (Some(wrist), Some(elbow)) = (at(wrist), at(elbow)) else {
        return from;
    };
    let palm = wrist + (wrist - elbow).normalize_or_zero() * 0.09;
    palm.lerp(from, smooth((t + 0.015) / 0.015))
}

/// How many of its lengths a batter's arm reaches, with the shoulder giving
/// toward the bat, before the body turns to help it, and the most it turns for
/// the back arm, in radians.
const STRETCH: f32 = 1.08;
const MOST_TURN: f32 = 1.6;
/// And back the other way, for the front arm.
const MOST_BACK: f32 = 0.3;
/// The most the chest turns on the hips.
const MOST_TWIST: f32 = 1.5;

/// How high a foot comes off the ground in a step at the crease.
const STEP_LIFT: f32 = 0.07;
/// How much more the knees bend for each metre of it, halfway, for both feet to
/// reach the ground.
const STEP_BEND: f32 = 0.2;

/// `body` with its feet stepping as `stance` moves: over each step the batter
/// leans into, first one foot goes and then the other, and each stays down
/// between. `loose` is 1 while they may move, and falls to 0 as the feet come
/// down where they are for a stroke.
pub fn stepping(stance: &Stance, body: &Body, loose: f32) -> Body {
    let mut out = *body;
    let axes = [
        (
            stance.across / ACROSS_STEP,
            stance.hand.mirror(Vec3::X),
            ACROSS_STEP,
        ),
        (stance.forward / FORWARD_STEP, Vec3::Z, FORWARD_STEP),
    ];
    for (at, way, long) in axes {
        let gone = at - at.floor();
        out.crouch += STEP_BEND * long * (PI * gone).sin() * loose;
        // Down the pitch the front foot leads; coming back, the back one.
        for (foot, u) in [
            (&mut out.front, 2.0 * gone),
            (&mut out.back, 2.0 * gone - 1.0),
        ] {
            let u = u.clamp(0.0, 1.0);
            *foot += way * (smooth(u) - gone) * long * loose;
            foot.y += STEP_LIFT * (PI * u).sin() * loose;
        }
    }
    out
}

/// The batter, seen from outside: holding `pose`'s bat, the body as
/// `body` has it, but turned as far as both hands need.
pub fn batter(look: Look, stance: &Stance, pose: &BatPose, body: &Body) -> Figure {
    let side = stance.hand.side();
    let (mut f, reach) = posture(look, stance, body);
    let [left, right] = pose.held(stance.hand);
    // The chest goes first, then takes the hips with it.
    let turned = |by: f32| {
        let chest = by.min((MOST_TWIST - reach.twist * side).max(0.0));
        Reach {
            twist: reach.twist + chest * side,
            hips: reach.hips + (by - chest) * side,
            ..reach
        }
    };
    let arm = arm_length(&f) * STRETCH;
    let wrists = glove_wrists(&grip(&f, pose, stance.hand));
    // How much further the back arm falls short of its glove than the front.
    let short = |by: f32| {
        let free = arms_free(&f, turned(by));
        let over = |shoulder, wrist: Vec3| {
            figure::joint(&free, shoulder).map_or(0.0, |s| {
                (wrist.distance(s.translation.into()) - arm).max(0.0)
            })
        };
        (over(Joint::RightShoulder, wrists[1]) - over(Joint::LeftShoulder, wrists[0])) * side
    };
    // Turn toward whichever that is, until neither is or both are as much.
    let (way, most) = match short(0.0) {
        s if s > 0.0 => (1.0, MOST_TURN),
        s if s < 0.0 => (-1.0, MOST_BACK),
        _ => (0.0, 0.0),
    };
    let (mut near, mut far) = (0.0, most);
    for _ in 0..8 {
        let mid = 0.5 * (near + far);
        if short(mid * way) * way > 0.0 {
            near = mid;
        } else {
            far = mid;
        }
    }
    let mut reach = turned(far * way);
    let free = arms_free(&f, reach);
    let local = |v: Vec3| Quat::from_rotation_y(-f.yaw) * v;
    let away = |shoulder: Joint, hand: Vec3| local(off_the_trunk(&free, shoulder, hand));
    let (to_left, to_right) = (
        away(Joint::LeftShoulder, left),
        away(Joint::RightShoulder, right),
    );
    // The top elbow goes where that forearm runs straight on into the hand.
    let top = grip(&f, pose, stance.hand)[if side > 0.0 { 0 } else { 1 }].turn;
    let wrist = local(top * TO_WRIST.normalize());
    let lead = |pole: Vec3, out: Vec3| {
        pole.normalize() * 1.3 + out * 0.5 + (wrist - out * wrist.dot(out).min(0.0)) * 1.5
    };
    // The bat carries on the line of the bottom forearm: that elbow goes to the
    // other side of the hands from the blade, but never into the body. A bat
    // swung across turns further than the arm does.
    let along = pose.along.normalize_or(Vec3::NEG_Y);
    let behind = local(-along);
    let straight = 1.0 - smooth((along.x.abs() - 0.3) / 0.4);
    let rear = |pole: Vec3, out: Vec3| {
        let in_line =
            pole.normalize() * 0.3 + (behind - out * behind.dot(out).min(0.0)) * 4.0 + out * 1.35;
        let swung = (pole.normalize() + out * 1.5).lerp(in_line, straight);
        // While the bat is up behind, it goes out to the batter's side instead,
        // toward the stumps, and not out in front of the chest.
        let aside = local(Vec3::NEG_Z) + out * 0.3 + Vec3::NEG_Y * 0.2;
        swung.normalize().lerp(aside.normalize(), body.raised)
    };
    (reach.left_elbow, reach.right_elbow) = if side > 0.0 {
        (
            lead(reach.left_elbow, to_left),
            rear(reach.right_elbow, to_right),
        )
    } else {
        (
            rear(reach.left_elbow, to_left),
            lead(reach.right_elbow, to_right),
        )
    };
    gripping(&mut f, pose, stance.hand, reach);
    f
}

/// Where the gloves' wrists are: what the arms reach for.
fn glove_wrists(gloves: &[Placed; 2]) -> [Vec3; 2] {
    std::array::from_fn(|i| {
        let back = if i == 0 { -1.0 } else { 1.0 };
        gloves[i].at + gloves[i].turn * (Vec3::X * back * 0.018 + TO_WRIST)
    })
}

/// The grip is the orthodox V: the V of thumb and forefinger on both hands
/// points down the back of the bat, this far round from its spine toward its
/// outside edge, in radians.
const V: f32 = 0.38;
/// How far round a hand its V is from its wrist, toward its back.
const WEB: f32 = 0.61;
/// Up a hand from the handle to the wrist in a glove's frame, in metres, as
/// `bake_gloves.py` slants it.
const TO_WRIST: Vec3 = Vec3::new(0.0, -0.0705, 0.0257);

/// The batter `f`'s gloves on `pose`'s bat, the left then the right. They stay
/// put on the handle however it is swung.
pub fn grip(f: &Figure, pose: &BatPose, hand: Hand) -> [Placed; 2] {
    let held = pose.held(hand);
    // From the batter's own eyes the sleeves would hide them so: there each
    // hand lines up with its own arm.
    if f.outfit == Outfit::Arms {
        return gloves(f, held.map(|p| (p, pose.along)));
    }
    let y = pose.along.normalize_or(Vec3::NEG_Y);
    let face = pose
        .face
        .reject_from_normalized(y)
        .normalize_or(y.any_orthonormal_vector());
    let edge = y.cross(face) * hand.side();
    std::array::from_fn(|i| {
        // The hands are mirrored, so with the Vs in line the wrists are not.
        let top = (i == 0) == (hand == Hand::Right);
        let (toward_edge, toward_spine) = if top { V - WEB } else { V + WEB }.sin_cos();
        let z = edge * toward_edge - face * toward_spine;
        let turn = Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z));
        Placed::held(art::GLOVES[i], held[i], turn)
    })
}

/// Puts `f`'s arms into its gloves on `pose`'s bat.
fn gripping(f: &mut Figure, pose: &BatPose, hand: Hand, reach: Reach) {
    let [left, right] = pose.held(hand);
    f.pose.hands = reaching(f, Some(left), Some(right), reach);
    let [left, right] = glove_wrists(&grip(f, pose, hand));
    f.pose.hands = reaching(f, Some(left), Some(right), reach);
}

/// In first person draw only the arms. Let both shoulders follow the
/// swing so the bottom hand can reach across on a pull or hook.
pub fn batter_within(look: Look, stance: &Stance, pose: &BatPose, body: &Body) -> Figure {
    let (mut f, mut reach) = posture(look, stance, body);
    f.paint.shoulders = 1.0;
    let side = stance.hand.side();
    // Keep the leading elbow ahead of the shoulder on the backlift.
    // As the chest turns through the ball the elbows open out sideways.
    let open = smooth((body.hips + body.twist - 1.05) / 1.25);
    let lead = Vec3::new(0.55 * side, -0.9, 0.18).lerp(Vec3::new(0.05 * side, -0.85, -1.0), open);
    let rear = Vec3::new(-0.7 * side, -1.0, -0.15).lerp(Vec3::new(-0.54 * side, -0.82, 1.2), open);
    [reach.left_elbow, reach.right_elbow] = if side > 0.0 {
        [lead, rear]
    } else {
        [rear, lead]
    };
    // The idle stands lopsided, which would put a left-hander's eye inside
    // their sleeve: their front shoulder goes where a right-hander's is.
    if stance.hand == Hand::Left {
        let there = front_shoulder(&Stance::new(Hand::Right));
        let here = front_shoulder(&Stance::new(Hand::Left));
        f.feet += stance.hand.mirror(there - here);
    }
    f.outfit = Outfit::Arms;
    gripping(&mut f, pose, stance.hand, reach);
    f
}

/// Where the batter's front shoulder is in the stance, as a right-hander's.
fn front_shoulder(stance: &Stance) -> Vec3 {
    let (f, reach) = posture(Look::OPENERS[0], stance, &crate::swing::LOOKING);
    let front = match stance.hand {
        Hand::Right => Joint::LeftShoulder,
        Hand::Left => Joint::RightShoulder,
    };
    figure::joint(&arms_free(&f, reach), front)
        .map_or(Vec3::ZERO, |a| stance.hand.mirror(a.translation.into()))
}

/// How far the head turns from side-on to watch the bowler, in radians: as far
/// as a neck goes easily, and the eyes do the rest.
const TO_THE_BOWLER: f32 = 1.2;

/// How long after the hit the batter's head starts to follow the ball, and the
/// seconds it takes to catch up with it.
const LOOKS_UP: f32 = 0.05;
const CATCHES_UP: f32 = 0.3;
/// How long after the hit the feet start round for a ball too far behind to be
/// watched over the shoulder, and the seconds that takes: some, and more the
/// further round.
const STEPS_ROUND: f32 = 0.35;
const ROUND_TAKES: (f32, f32) = (0.45, 0.3);

/// How far over the shoulder they watch one from where they stand, in radians:
/// less than a neck turns, for the ball to go on a little.
const AT_EASE: f32 = 0.9;

/// The furthest a head turns from the way the chest faces, in radians, with the
/// eyes to do the rest, and from the way its figure faces.
const NECK: f32 = 1.6;
const MOST_LOOK: f32 = 1.7;

/// `a`, an angle, as the nearest to `about` that is the same way.
fn wrapped(a: f32, about: f32) -> f32 {
    about + (a - about + PI).rem_euclid(2.0 * PI) - PI
}

/// `off` the way something faces, in radians, eased back to 0 for what is right
/// behind, so that a look never snaps from one side to the other.
fn eased(off: f32) -> f32 {
    let off = wrapped(off, 0.0);
    off.signum() * off.abs().min((PI - off.abs()) * 2.0)
}

/// Where `played`'s ball is at `t`: on its way or in the hands.
fn ball_at(played: &Played, t: f32) -> Vec3 {
    held(played, t).unwrap_or_else(|| played.path.at(t))
}

/// Has the `hand`ed batter `f`, who hit `played` with the bat at `pose`, watch
/// where the ball goes at `t`: with the head as far as a neck turns, and once
/// the bat is through, stepping round for one that goes behind.
pub fn watches_the_shot(f: &mut Figure, pose: &mut BatPose, hand: Hand, played: &Played, t: f32) {
    let (Some(hit), Hands::Reach(mut reach)) = (played.bat, f.pose.hands) else {
        return;
    };
    let side = hand.side();
    let (yaw, feet) = (f.yaw, f.feet);
    // Round from the way they face, by way of the bowler to the leg side.
    let round = |ball: Vec3| (facing_to(feet, ball) - yaw) * side;

    // The feet go to where it ends up, over the shoulder they hit it past.
    let end = played.throw.map(|throw| throw.released).or(played.live);
    let there = ball_at(played, end.unwrap_or(played.dead));
    let leg = hand.mirror(there - feet).x > 0.0;
    let there = wrapped(round(there), if leg { PI } else { 0.0 });
    let chest = crate::swing::STANCE.hips + crate::swing::STANCE.twist;
    let most = there - (chest + (there - chest).clamp(-AT_EASE, AT_EASE));
    // Unless they have set off.
    let until = played.legs.first().map_or(t, |leg| t.min(leg.start));
    let u = (until - hit - STEPS_ROUND) / (ROUND_TAKES.0 + ROUND_TAKES.1 * most.abs());
    let turn = most * smooth(u);
    if turn != 0.0 {
        let leg = leg_length(f);
        let ankles = [Joint::LeftFoot, Joint::RightFoot]
            .map(|j| figure::joint(f, j).map_or(feet, |a| a.translation.into()));
        let front = usize::from(side < 0.0);
        let by = |a: f32| Quat::from_rotation_y(a * side);
        f.yaw += turn * side;
        // First one foot and then the other, each staying down between.
        for (i, ankle) in ankles.into_iter().enumerate() {
            let u = if i == front { 2.0 * u } else { 2.0 * u - 1.0 };
            let (from, u) = (ankle - feet, u.clamp(0.0, 1.0));
            let mut off = by(most * smooth(u)) * from - by(turn) * from;
            off.y += STEP_LIFT * (PI * u).sin();
            let off = Quat::from_rotation_y(-f.yaw) * off / leg;
            reach.feet[i] = Some(reach.feet[i].unwrap_or(Vec3::ZERO) + off);
        }
        pose.grip = feet + by(turn) * (pose.grip - feet);
        pose.along = by(turn) * pose.along;
        pose.face = by(turn) * pose.face;
    }

    let chest = (reach.hips + reach.twist) * side;
    // On the side it ends up, however far the chest is swung the other way.
    let ball = there + eased(round(ball_at(played, t)) - there) - turn;
    let to = ball.clamp(chest - NECK, chest + NECK);
    let u = smooth((t - hit - LOOKS_UP) / CATCHES_UP);
    let look = TO_THE_BOWLER + (to.clamp(-MOST_LOOK, MOST_LOOK) - TO_THE_BOWLER) * u;
    reach.look = Some(look * side);
    f.pose.hands = Hands::Reach(reach);
}

/// `f`, a batter between the wickets, looking to `played`'s ball at `t` unless
/// they are running.
fn looking_on(mut f: Figure, played: &Played, t: f32) -> Figure {
    let Some(hit) = played.bat else { return f };
    let stands = 1.0 - smooth((f.pose.speed - 0.3) / 1.5);
    let much = stands * smooth((t - hit - LOOKS_UP) / CATCHES_UP);
    if much == 0.0 {
        return f;
    }
    let to = eased(facing_to(f.feet, ball_at(played, t)) - f.yaw).clamp(-NECK, NECK);
    f.pose.hands = Hands::Reach(match f.pose.hands {
        Hands::Reach(r) => {
            let was = r.look.unwrap_or(0.0);
            Reach {
                look: Some(was + (to - was) * much),
                ..r
            }
        }
        _ => Reach {
            look: Some(to),
            weight: much,
            ..Reach::default()
        },
    });
    f
}

/// The batter standing as `body` has it, and that as a reach without hands.
fn posture(look: Look, stance: &Stance, body: &Body) -> (Figure, Reach) {
    let side = stance.hand.side();
    let yaw = -FRAC_PI_2 * side;
    let world = |p: Vec3| stance.hand.mirror(p);
    let shift = world(body.shift);
    let f = padded(look, stance.feet() + shift, yaw, Pose::default());
    // A right-hander's front foot is the left.
    let (mut front, mut back) = (world(body.front) - shift, world(body.back) - shift);
    // The idle has its left foot forward, a left-hander's back one: theirs
    // go where a right-hander's do.
    if stance.hand == Hand::Left {
        let [f_there, b_there] = standing_feet(Hand::Right);
        let [f_here, b_here] = standing_feet(Hand::Left);
        front += world(f_there - f_here);
        back += world(b_there - b_here);
    }
    let (left_foot, right_foot) = if side > 0.0 {
        (front, back)
    } else {
        (back, front)
    };
    // Each foot from where it stood, in the figure's frame and leg lengths.
    let leg = leg_length(&f);
    let local = |d: Vec3| Quat::from_rotation_y(-yaw) * d / leg;
    // Keep the leading elbow up on the drive, the bottom arm tucked.
    let lead = Vec3::new(side, -0.16, 0.32);
    let rear = Vec3::new(-0.7 * side, -1.0, -0.15);
    // The idle leads with its left shoulder. Square it from the hips before it
    // bends, or one shoulder drops below the other.
    let square = -lead_shoulder(&f);
    let reach = Reach {
        left_elbow: if side > 0.0 { lead } else { rear },
        right_elbow: if side > 0.0 { rear } else { lead },
        twist: (body.twist - square) * side,
        hips: body.hips * side + square,
        lean: body.lean,
        crouch: body.crouch,
        feet: [Some(local(left_foot)), Some(local(right_foot))],
        look: Some(TO_THE_BOWLER * side),
        ..Reach::default()
    };
    (f, reach)
}

/// Where the idle has a `hand`ed batter's front foot, then the back one,
/// as a right-hander's.
fn standing_feet(hand: Hand) -> [Vec3; 2] {
    let stance = Stance::new(hand);
    let yaw = -FRAC_PI_2 * hand.side();
    let f = padded(Look::OPENERS[0], stance.feet(), yaw, Pose::default());
    let feet = match hand {
        Hand::Right => [Joint::LeftFoot, Joint::RightFoot],
        Hand::Left => [Joint::RightFoot, Joint::LeftFoot],
    };
    feet.map(|j| {
        figure::joint(&f, j).map_or(Vec3::ZERO, |a| {
            // Along the ground: each ankle keeps its own height.
            hand.mirror(a.translation.into()) * Vec3::new(1.0, 0.0, 1.0)
        })
    })
}

/// How far `f`'s idle has its left shoulder ahead of its right: radians
/// about the spine.
fn lead_shoulder(f: &Figure) -> f32 {
    let still = arms_free(f, Reach::default());
    let at = |j: Joint| figure::joint(&still, j).map(|a| Vec3::from(a.translation));
    let (Some(l), Some(r)) = (at(Joint::LeftShoulder), at(Joint::RightShoulder)) else {
        return 0.0;
    };
    let across = Quat::from_rotation_y(-f.yaw) * (l - r);
    (-across.z).atan2(across.x)
}

/// From `f`'s shoulder to its wrist, the arm straight.
fn arm_length(f: &Figure) -> f32 {
    let at = |j: Joint| figure::joint(f, j).map(|a| Vec3::from(a.translation));
    match (
        at(Joint::LeftShoulder),
        at(Joint::LeftElbow),
        at(Joint::LeftHand),
    ) {
        (Some(s), Some(e), Some(h)) => s.distance(e) + e.distance(h),
        _ => 0.27 * f.scale,
    }
}

/// Which way is out from `f`'s spine to the middle of its arm from
/// `shoulder` to `hand`.
fn off_the_trunk(f: &Figure, shoulder: Joint, hand: Vec3) -> Vec3 {
    let at = |j: Joint| figure::joint(f, j).map(|a| Vec3::from(a.translation));
    let (Some(hips), Some(chest), Some(shoulder)) =
        (at(Joint::Hips), at(Joint::Chest), at(shoulder))
    else {
        return Vec3::ZERO;
    };
    let up = (chest - hips).normalize_or(Vec3::Y);
    (shoulder.midpoint(hand) - hips)
        .reject_from_normalized(up)
        .normalize_or_zero()
}

/// How far the batter's head has moved from where `Stance::eyes` has it,
/// holding `pose`'s bat with the body as `body` has it.
pub fn head_moved(stance: &Stance, pose: &BatPose, body: &Body) -> Vec3 {
    let head = |b: &Body| {
        figure::joint(
            &batter_within(Look::OPENERS[0], stance, pose, b),
            Joint::Head,
        )
        .map(|a| Vec3::from(a.translation))
    };
    match (head(body), head(&crate::swing::LOOKING)) {
        (Some(now), Some(then)) => now - then,
        _ => Vec3::ZERO,
    }
}

/// From `f`'s hips to its ankle, standing.
fn leg_length(f: &Figure) -> f32 {
    let at = |j: Joint| figure::joint(f, j).map(|a| Vec3::from(a.translation));
    match (at(Joint::Hips), at(Joint::LeftKnee), at(Joint::LeftFoot)) {
        (Some(h), Some(k), Some(a)) => h.distance(k) + k.distance(a),
        _ => 0.45 * f.scale,
    }
}

/// When the fielders know they have a wicket, if they get one.
pub fn celebrates(p: &Played) -> Option<f32> {
    match p.outcome {
        // Not before it is safe in the hands.
        Outcome::Out(Dismissal::Caught { .. }) => p.chase.map(|c| c.arrive),
        Outcome::Out(Dismissal::RunOut { .. }) => p.throw.map(|t| t.done() + 0.2),
        Outcome::Out(_) => Some(p.bat.or(p.pads).or(p.stumps).unwrap_or(p.dead) + 0.5),
        _ => None,
    }
}

/// The field, the bowler among them, then the umpire and the non-striker,
/// `t` seconds from release.
pub fn others(
    delivery: &Delivery,
    played: Option<&Played>,
    sides: Sides,
    partner: Look,
    t: f32,
) -> Vec<Figure> {
    let fielding = sides.fielding.strip();
    let field = &delivery.field;
    let mut out = Vec::new();
    let celebrate = played.and_then(celebrates);
    let chase = played.and_then(going);
    let striker = Vec3::new(0.0, 0.0, 1.0);
    // Off the bat, every eye goes to the ball.
    let watched = |t: f32| {
        let p = played?;
        let hit = p.bat?;
        Some((ball_at(p, t), smooth((t - hit - 0.1) / 0.35)))
    };
    for (k, f) in field.iter().enumerate() {
        let at = Vec3::new(f.at.x, 0.0, f.at.y);
        let from = Vec3::new(f.from.x, 0.0, f.from.y);
        let chaser = chase.filter(|c| c.by == k);
        // Until a ball comes to them.
        let waiting = |t: f32| {
            let fig = match f.role {
                _ if f.keeper() => keeper(k, at, delivery, played, t),
                // Running in, bowling, following through.
                Role::Bowler => self::bowler(delivery, t),
                _ if f.going != Vec2::ZERO => jogging(k, f, striker, t),
                _ => walking_in(k, f.gone, (from, at), striker, t),
            };
            match watched(t) {
                Some((ball, turn)) => watching(fig, ball, turn),
                None => fig,
            }
        };
        let fig = match (chaser, played) {
            (Some(c), Some(p)) if t > c.start => {
                let run = |t: f32| match p.outcome {
                    Outcome::Four | Outcome::Six => after(k, &c, p, t),
                    _ => chasing(k, &c, p, t),
                };
                setting_off(&waiting(c.start), &run(c.start), run(t), t - c.start)
            }
            _ => match played.and_then(|p| Some((p, taker(p, k)?))) {
                Some((p, (set_off, throw, meet))) if t > set_off => {
                    let from = waiting(set_off);
                    let way = (from.feet, over_the_stumps(p, &throw));
                    let run = |t| to_the_stumps(k, way, set_off, (&throw, meet), t);
                    setting_off(&from, &run(set_off), run(t), t - set_off)
                }
                _ => waiting(t),
            },
        };
        let fig = built(dressed(fig, fielding), partner.build);
        // The bowler pulls up first.
        let celebrate = celebrate.map(|c| match f.role {
            Role::Bowler => c.max(FOLLOW),
            _ => c,
        });
        out.push(match celebrate {
            // The catcher holds the ball up instead.
            Some(c) if t > c && fig.pose.speed < 0.1 && chaser.is_none() => cheer(fig, t - c),
            _ => fig,
        });
    }
    let clear = clear_of(delivery);
    out.push(built(umpire(clear, played, t), partner.build));
    let waits = non_striker(partner, clear, t);
    let ns = match played.and_then(|p| Some((p, p.legs.first()?.start))) {
        Some((p, start)) if t > start => {
            let from = non_striker(partner, clear, start);
            let at = from.feet.with_y(0.0);
            let run = |t| between_the_wickets(partner, p, at, at.x, t);
            setting_off(&from, &run(start), run(t), t - start)
        }
        _ => waits,
    };
    let ns = played.map_or(ns, |p| looking_on(ns, p, t));
    out.push(dressed(ns, sides.batting.strip()));
    out
}

/// The side of the stumps that the umpire and the non-striker stand on, clear
/// of the bowler of `d`: 1 or -1.
fn clear_of(d: &Delivery) -> f32 {
    -d.action.lane()
}

/// Across the pitch from its middle, the striker's way down it: the other
/// side from the non-striker's.
const STRIKER_RUNS: f32 = 0.95;
/// How far ahead of a running batter's feet the bat reaches: it is over the
/// popping crease as the run is made.
const BAT_AHEAD: f32 = 0.9;
/// How far they run on past there, and the seconds that turning back for
/// another takes out of their stride.
const RUNS_ON: f32 = 1.35;
const CHECKS: f32 = 0.25;
/// Seconds a batter takes to turn round.
const TURNING: f32 = 0.24;

/// The striker once `played` has them running, from `was`, how they are as
/// they set off.
pub fn striker_running(look: Look, played: &Played, t: f32, was: &Figure) -> Option<Figure> {
    let start = played.legs.first()?.start;
    let across = -clear_of(&played.delivery) * STRIKER_RUNS;
    let run = |t| between_the_wickets(look, played, was.feet, across, t);
    let on = || setting_off(was, &run(start), looking_on(run(t), played, t), t - start);
    (t > start).then(on)
}

/// When `played` goes over the rope, if it does: no run counts then, and the
/// batters who are running stop.
pub fn over_the_rope(played: &Played) -> Option<f32> {
    let boundary = matches!(played.outcome, Outcome::Four | Outcome::Six);
    played.live.filter(|_| boundary)
}

/// Metres a running batter takes to pull up, and seconds before they walk back.
const PULLS_UP: f32 = 1.2;
const PULLED_UP: f32 = 0.6;
/// How fast they walk back.
const WALKS_BACK: f32 = 2.0;

/// The batter `look` between the wickets for `played`, from `from`, `across`
/// from the pitch's middle. Once it is a boundary they go back to `from`.
fn between_the_wickets(look: Look, played: &Played, from: Vec3, across: f32, t: f32) -> Figure {
    let Some(over) = over_the_rope(played).filter(|&over| t > over) else {
        return on_the_run(look, played, from, across, t);
    };
    let was = on_the_run(look, played, from, across, over);
    let ahead = Quat::from_rotation_y(was.yaw) * Vec3::Z;
    let pace = was.pose.speed;
    let slowing = |since: f32| PULLS_UP * (1.0 - (-pace * since / PULLS_UP).exp());
    let since = t - over;
    let stop = was.feet + ahead * slowing(PULLED_UP);
    let back = (from - stop).with_y(0.0);
    let far = back.length();
    let walked = (since - PULLED_UP).max(0.0);
    let time = far / WALKS_BACK + BATTER_GETS_GOING / 2.0;
    let slowed = slowing(PULLED_UP.min(since));
    let steps = slowed * strides(pace.max(1.0));
    let (feet, speed, steps) = if since < PULLED_UP {
        let left = pace * (1.0 - slowed / PULLS_UP);
        (was.feet + ahead * slowed, left, steps)
    } else {
        let (gone, speed, _) = dash(far, time, BATTER_GETS_GOING, walked);
        let speed = if walked < time { speed } else { 0.0 };
        let on = back.normalize_or_zero() * gone;
        (stop + on, speed, steps + gone * strides(WALKS_BACK))
    };
    // Round to walk back, and round again once there.
    let turned =
        |yaw: f32, to: f32, u: f32| yaw + ((to - yaw + PI).rem_euclid(2.0 * PI) - PI) * smooth(u);
    let home = if far > 0.1 {
        facing_to(stop, from)
    } else {
        was.yaw
    };
    let looks = facing_to(from, from.with_z(PITCH / 2.0));
    let yaw = turned(was.yaw, home, walked / (2.0 * TURNING));
    let yaw = turned(yaw, looks, (walked - time) / (2.0 * TURNING));
    padded(
        look,
        feet,
        yaw,
        Pose {
            phase: (was.pose.phase + steps).rem_euclid(1.0),
            speed,
            clock: t,
            ..Pose::default()
        },
    )
}

/// The batter `look`, running the runs of `played`, or waiting between them: from
/// `from`, then up and down the pitch `across` from its middle.
fn on_the_run(look: Look, played: &Played, from: Vec3, across: f32, t: f32) -> Figure {
    let ends = [
        Vec3::new(across, 0.0, POPPING + BAT_AHEAD),
        Vec3::new(across, 0.0, PITCH - POPPING - BAT_AHEAD),
    ];
    // The striker's first run is to the far end, the other's to the near.
    let away = usize::from(from.z < PITCH / 2.0);
    let k = played.legs.iter().rposition(|l| t >= l.start).unwrap_or(0);
    let leg = played.legs[k];
    let to = ends[(away + k) % 2];
    let since = t - leg.start;
    // At full pace still as the last run was made, they are carried on a
    // little, whether another follows or not.
    let (start, carried) = match k.checked_sub(1).map(|j| played.legs[j]) {
        None => (from, 0.0),
        Some(last) => {
            let line = ends[(away + k + 1) % 2];
            let on = (line - to).normalize_or_zero();
            let pace = PITCH / (last.end - last.start);
            let waited = leg.start - last.end;
            if waited > 0.0 {
                (line + on * ran_on(pace, waited), 0.0)
            } else {
                (line, -pace * since * (-since / CHECKS).exp())
            }
        }
    };
    let dist = start.distance(to);
    let (gone, speed, pace) = dash(dist, leg.end - leg.start, BATTER_GETS_GOING, since);
    let after = t - leg.end;
    let (gone, speed) = if after > 0.0 {
        let on = ran_on(pace, after);
        (dist + on, pace * (1.0 - on / RUNS_ON))
    } else {
        (gone + carried, speed)
    };
    let ahead = facing_to(start, to);
    // Round at the end of a run, whether for another or to look.
    let yaw = if k > 0 && t < leg.start + TURNING {
        ahead + PI * (1.0 - smooth((t - leg.start) / TURNING))
    } else {
        ahead
    };
    padded(
        look,
        start + (to - start).normalize_or_zero() * gone,
        yaw,
        Pose {
            phase: (SQUARE + (gone - dist) * strides(pace.max(1.0))).rem_euclid(1.0),
            speed,
            clock: t,
            ..Pose::default()
        },
    )
}

/// How a batter carries the bat while running, in the right hand.
pub fn bat_carried(f: &Figure) -> Option<BatPose> {
    let hand = figure::joint(f, Joint::RightHand)?;
    let turn = Quat::from_rotation_y(f.yaw);
    Some(BatPose {
        grip: hand.translation.into(),
        along: turn * Vec3::new(-0.12, -0.75, 0.6),
        face: turn * Vec3::new(0.0, -0.6, -0.75),
    })
}

/// The gloves of a batter carrying `pose`'s bat.
pub fn gloves_carrying(f: &Figure, pose: &BatPose) -> [Placed; 2] {
    let free = figure::joint(f, Joint::LeftHand).map_or(pose.grip, |a| a.translation.into());
    let ahead = Quat::from_rotation_y(f.yaw) * Vec3::Z;
    gloves(f, [(free, ahead), (pose.grip, pose.along)])
}

/// How far back from the stumps somebody stands over them, and how far in front
/// of themselves they take a throw there.
const OVER: f32 = 0.55;
const IN_FRONT: f32 = 0.42;

/// Where somebody stands over the stumps for `throw`: with the stumps between
/// them and it, so that it comes to them from in front. While the striker is
/// still at the crease the keeper stays behind the stumps, out of the way.
fn over_the_stumps(played: &Played, throw: &Throw) -> Vec3 {
    let stumps = Vec3::Z * throw.end.z();
    if throw.end == End::Striker && played.legs.is_empty() {
        return stumps - Vec3::Z * OVER;
    }
    stumps - (throw.from - stumps).with_y(0.0).normalize_or(Vec3::Z) * OVER
}

/// When fielder `k` sets off to stand over the stumps for `played`'s throw,
/// if they are the one who does.
fn taker(played: &Played, k: usize) -> Option<(f32, Throw, Vec3)> {
    let throw = played.thrown()?;
    let role = match throw.end {
        End::Striker => Role::Keeper,
        End::Bowler => Role::Bowler,
    };
    let mine = played.delivery.field[k].role == role && played.chase.is_none_or(|c| c.by != k);
    let follow = if role == Role::Bowler { 0.9 } else { 0.35 };
    mine.then_some((played.bat? + follow, throw, met_at(played, &throw)))
}

/// Where `throw` ends: on the bails to run somebody out, and with nobody to run
/// out in the hands of whoever stands over them, held out to meet it.
fn met_at(played: &Played, throw: &Throw) -> Vec3 {
    let to = throw.to();
    if throw.aim != Aim::Taken || played.run_out_at().is_some() {
        return to;
    }
    let stands = over_the_stumps(played, throw);
    let out = (throw.from - stands).with_y(0.0).normalize_or(Vec3::Z);
    (stands + out * IN_FRONT).with_y(to.y + 0.2)
}

/// How near the stumps anyone runs on the way round them.
const ROUND_THEM: f32 = 0.5;

/// How far aside to step from the line `from` one place `to` another, `gone`
/// metres along it, to go round `stumps` and not through them.
fn round(stumps: Vec3, from: Vec3, to: Vec3, gone: f32) -> Vec3 {
    let dist = from.distance(to);
    let way = (to - from).normalize_or_zero();
    let past = (stumps - from).dot(way);
    let off = from + way * past - stumps;
    if past <= 0.0 || past >= dist || off.length() >= ROUND_THEM {
        return Vec3::ZERO;
    }
    let aside = off.normalize_or(way.cross(Vec3::Y));
    let out = smooth((gone - past + 1.5) / 1.5) * (1.0 - smooth((gone - past) / (dist - past)));
    aside * (ROUND_THEM - off.length()) * out
}

/// Fielder `n` going from `from` to stand at `to`, over the stumps, there in
/// time for `throw` if they can be, and taking it.
fn to_the_stumps(
    n: usize,
    (from, to): (Vec3, Vec3),
    set_off: f32,
    (throw, hold): (&Throw, Vec3),
    t: f32,
) -> Figure {
    let dist = from.distance(to);
    let time = (dist / SPRINT + GET_GOING)
        .max((dist / 4.5).min(throw.arrives - set_off - 0.4))
        .max(0.1);
    let (gone, speed, pace) = running(dist, time, GET_GOING, t - set_off);
    let there = smooth((t - set_off - time + 0.35) / 0.35);
    let ahead = facing_to(from, to);
    let turn = (facing_to(to, throw.from) - ahead + PI).rem_euclid(2.0 * PI) - PI;
    let mut f = person(
        n + 2,
        from + (to - from).normalize_or_zero() * gone
            + round(Vec3::Z * throw.end.z(), from, to, gone),
        ahead + turn * there,
        Pose {
            phase: (SQUARE + (gone - dist) * strides(pace.max(1.0))).rem_euclid(1.0),
            speed,
            clock: t,
            ..Pose::default()
        },
    );
    let ready = there * smooth((t - throw.arrives + 0.6) / 0.35);
    if ready > 0.0 && throw.aim != Aim::Wild {
        let side = Quat::from_rotation_y(f.yaw) * Vec3::X * 0.07;
        f.pose.hands = reaching(
            &f,
            Some(hold + side),
            Some(hold - side),
            Reach {
                lean: 0.55,
                crouch: 0.2,
                weight: ready,
                ..Reach::default()
            },
        );
    }
    f
}

/// `played`'s chase from where the fielder is when it starts: the bowler has
/// followed through down the pitch by then, and needs longer to get back.
fn going(played: &Played) -> Option<Chase> {
    let mut c = played.chase?;
    if played.delivery.field[c.by].role == Role::Bowler {
        let hit = played.bat.unwrap_or(c.start);
        c.start = c.start.min(c.arrive - 0.8).max(hit);
        c.from = bowler(&played.delivery, c.start).feet;
    }
    if matches!(played.outcome, Outcome::Four | Outcome::Six) {
        // Beaten anyway: no faster than they can run.
        c.arrive = c
            .arrive
            .max(c.start + c.from.distance(c.to) / SPRINT + GET_GOING);
    }
    Some(c)
}

/// The fastest a fielder runs, metres a second.
const SPRINT: f32 = 7.5;

/// Where in the stride the feet come together: runs end here, so that the
/// last step sets down where the figure stands.
const SQUARE: f32 = 0.2;

/// Seconds a fielder takes to get up to speed, and to pull up.
const GET_GOING: f32 = 0.3;
/// And a batter, in pads.
const BATTER_GETS_GOING: f32 = 0.6;

/// How far someone has run, `t` seconds into covering `dist` in `time` and
/// taking `ease` seconds to get up to speed and to pull up, how fast they are
/// going, and their pace between.
fn running(dist: f32, time: f32, ease: f32, t: f32) -> (f32, f32, f32) {
    let ease = ease.min(time / 2.0);
    let pace = dist / (time - ease);
    let t = t.clamp(0.0, time);
    // The way run while getting to `u` seconds' worth of speed.
    let part = |u: f32| pace * u * u / (2.0 * ease);
    let left = time - t;
    if t < ease {
        (part(t), pace * t / ease, pace)
    } else if left < ease {
        (dist - part(left), pace * left / ease, pace)
    } else {
        (pace * (t - ease / 2.0), pace, pace)
    }
}

/// `running`, without pulling up: at full pace still as it is covered.
fn dash(dist: f32, time: f32, ease: f32, t: f32) -> (f32, f32, f32) {
    let ease = ease.min(time);
    let pace = dist / (time - ease / 2.0);
    let t = t.clamp(0.0, time);
    if t < ease {
        (pace * t * t / (2.0 * ease), pace * t / ease, pace)
    } else {
        (pace * (t - ease / 2.0), pace, pace)
    }
}

/// How far on a batter at `pace` is, `since` seconds after making a run.
fn ran_on(pace: f32, since: f32) -> f32 {
    RUNS_ON * (1.0 - (-pace * since / RUNS_ON).exp())
}

/// `run`, `since` seconds after `from` broke into it as `first`: turning,
/// falling into step, and letting the hands go as they get going.
fn setting_off(from: &Figure, first: &Figure, mut run: Figure, since: f32) -> Figure {
    let u = smooth(since / GET_GOING);
    let turn = (run.yaw - from.yaw + PI).rem_euclid(2.0 * PI) - PI;
    run.yaw = from.yaw + turn * u;
    let step = (from.pose.phase - first.pose.phase + 0.5).rem_euclid(1.0) - 0.5;
    run.pose.phase = (run.pose.phase + step * (1.0 - u)).rem_euclid(1.0);
    run.pose.speed += from.pose.speed * (1.0 - u);
    run.pose.clock = from.pose.clock + since;
    run.feet += (from.feet - first.feet) * (1.0 - u);
    run.pose.hands = between(from.pose.hands, run.pose.hands, u);
    run
}

/// Hands `u` of the way from `a`'s place to `b`'s.
fn between(a: Hands, b: Hands, u: f32) -> Hands {
    let none = Reach {
        weight: 0.0,
        ..Reach::default()
    };
    let reach = |h| match h {
        Hands::Reach(r) => r,
        _ => none,
    };
    let (a, b) = (reach(a), reach(b));
    let (from, to) = (a.weight * (1.0 - u), b.weight * u);
    let weight = from + to;
    if weight <= 0.0 {
        return Hands::Free;
    }
    let k = to / weight;
    let at = |a: f32, b: f32| a + (b - a) * k;
    let place = |a: Option<Vec3>, b: Option<Vec3>| match (a, b) {
        (Some(a), Some(b)) => Some(a.lerp(b, k)),
        _ => a.or(b),
    };
    Hands::Reach(Reach {
        left: place(a.left, b.left),
        right: place(a.right, b.right),
        left_elbow: a.left_elbow.lerp(b.left_elbow, k),
        right_elbow: a.right_elbow.lerp(b.right_elbow, k),
        twist: at(a.twist, b.twist),
        lean: at(a.lean, b.lean),
        crouch: at(a.crouch, b.crouch),
        hips: at(a.hips, b.hips),
        feet: std::array::from_fn(|i| place(a.feet[i], b.feet[i])),
        look: if k < 0.5 { a.look } else { b.look },
        weight,
    })
}

/// Seconds from release over which a fielder the captain has moved goes
/// across from where they stood for the last ball, before walking in.
const MOVE_FROM: f32 = -3.2;
const MOVE_TO: f32 = -1.8;

/// The fielder `f` jogging to another place while the bowler waits or runs in.
fn jogging(n: usize, f: &Fielder, striker: Vec3, t: f32) -> Figure {
    let at = Vec3::new(f.at.x, 0.0, f.at.y);
    let going = Vec3::new(f.going.x, 0.0, f.going.y);
    let was = walking_in(n, f.gone, (at, at), striker, t);
    let toward = (striker - at).normalize_or(Vec3::Z);
    let velocity = going + toward * was.pose.speed;
    let speed = velocity.length();
    let turn = (facing_to(Vec3::ZERO, going) - was.yaw + PI).rem_euclid(2.0 * PI) - PI;
    let mut now = was;
    now.yaw += turn * smooth(going.length() / 2.0);
    now.pose.speed = speed;
    if speed > 0.6 {
        now.pose.hands = Hands::default();
    }
    now
}

/// A fielder going across `from` one place to `at` another, if the field moved,
/// then walking in with the bowler, then set, crouched, hands ready. They have
/// jogged `gone` metres before.
fn walking_in(n: usize, gone: f32, (from, at): (Vec3, Vec3), striker: Vec3, t: f32) -> Figure {
    let jogged = gone * strides(shift::JOG);
    let toward = (striker - at).normalize_or(Vec3::Z);
    let back = toward * 2.2;
    let across = from.distance(at);
    let go = smooth((t - MOVE_FROM) / (MOVE_TO - MOVE_FROM));
    let walk = smooth((t + 1.8) / 1.8);
    let feet = (from - back).lerp(at - back, go) + back * walk;
    let crossing = across > 0.05 && (MOVE_FROM..MOVE_TO).contains(&t);
    // Walking in, they slow to a stop as the ball is bowled.
    let (speed, pace) = if crossing {
        // The smoothstep's mean pace, a little over its peak's half.
        let speed = 1.5 * across / (MOVE_TO - MOVE_FROM);
        (speed, speed.max(1.3))
    } else {
        (2.2 * smooth_rate((t + 1.8) / 1.8) / 1.8, 1.3)
    };
    let gone = go * across + walk * 2.2;
    let facing = if crossing {
        facing_to(from, at)
    } else {
        facing_to(at, striker)
    };
    let mut f = person(
        n + 2,
        feet,
        facing,
        Pose {
            phase: (jogged + gone * strides(pace)).rem_euclid(1.0),
            speed,
            clock: t + n as f32,
            ..Pose::default()
        },
    );
    let still = 1.0 - smooth(speed / 0.6);
    if still > 0.0 {
        motion::ease(&mut f, t + n as f32, still);
    }
    let set = smooth((t + 0.3) / 0.3) * (1.0 - smooth((t - 1.2) / 0.6));
    if set > 0.0 {
        let ready = Hands::Reach(Reach {
            left: Some(Vec3::new(-0.15, -0.6, 0.6)),
            right: Some(Vec3::new(0.15, -0.6, 0.6)),
            lean: 0.4,
            crouch: 0.15,
            weight: 1.0,
            ..Reach::default()
        });
        f.pose.hands = between(f.pose.hands, ready, set);
    }
    f
}

/// When and where a `delivery` that nothing stops reaches the keeper.
fn behind_the_stumps(delivery: &Delivery) -> (f32, Vec3) {
    let keeper = &delivery.field[0];
    let z = (keeper.at.y + ARMS).max(KEEPER_Z);
    let flight = &delivery.flight;
    let at = flight.crossing(z, 0.0).unwrap_or(flight.end());
    (at, flight.at(at))
}

/// Where the keeper has the ball `since` seconds after it came to them at
/// `ball`: brought in to the chest.
fn gathered(delivery: &Delivery, ball: Vec3, since: f32) -> Vec3 {
    let chest = Vec3::new(ball.x, 1.15, delivery.field[0].at.y + 0.38);
    ball.lerp(chest, smooth((since - 0.15) / 0.5))
}

/// The keeper, crouched behind the stumps, moving across and rising to take
/// the ball as it comes.
fn keeper(n: usize, at: Vec3, delivery: &Delivery, played: Option<&Played>, t: f32) -> Figure {
    let (takes, ball) = behind_the_stumps(delivery);
    // Until bat or pad stops it, or once past them, it is coming.
    let stopped = played
        .and_then(|p| p.bat.or(p.pads).or(p.stumps))
        .unwrap_or(f32::INFINITY);
    let coming = t.min(stopped);
    let across = smooth((coming - 0.15) / (takes - 0.2).max(0.1));
    let feet = at + Vec3::X * (ball.x - at.x) * across;
    let mut f = person(
        n + 2,
        feet,
        0.0,
        Pose {
            clock: t,
            ..Pose::default()
        },
    );
    let rise = smooth((t - 0.2) / 0.5);
    f.pose.hands = Hands::Reach(Reach {
        left: Some(Vec3::new(-0.25, -0.75, 0.55).lerp(Vec3::new(-0.3, -0.1, 0.9), rise)),
        right: Some(Vec3::new(0.25, -0.75, 0.55).lerp(Vec3::new(0.3, -0.1, 0.9), rise)),
        lean: 0.7 - 0.4 * rise,
        crouch: 0.45 * (1.0 - rise) + 0.1,
        ..Reach::default()
    });
    if stopped < takes {
        return f;
    }
    let ready = smooth((t - takes + 0.35) / 0.3);
    if ready > 0.0 {
        // A step to a low one, which their arms are too short for.
        f.feet.z += 0.22 * low(ball) * ready;
        let hold = gathered(delivery, ball, t - takes);
        let low = low(hold);
        let to = reaching(
            &f,
            Some(hold + Vec3::X * 0.07),
            Some(hold - Vec3::X * 0.07),
            Reach {
                lean: 0.3 + 0.9 * low,
                crouch: 0.1 + 0.4 * low,
                ..Reach::default()
            },
        );
        f.pose.hands = between(f.pose.hands, to, ready);
    }
    f
}

/// Metres a second under which a ball is going nowhere much.
const STOPPED: f32 = 1.5;

/// How far in front of a fielder's feet the ball is taken.
const ARMS: f32 = 0.3;

/// Where `played`'s chasing fielder takes the ball: the ball there, where
/// they stand to take it, and the way they face.
fn taking(c: &Chase, played: &Played) -> (Vec3, Vec3, Vec3) {
    let ball = played.path.at(c.arrive);
    let flat = Vec3::new(ball.x, 0.0, ball.z);
    // Facing the way the ball comes, or along their run to one that has all
    // but stopped, or that they have run down from behind.
    const LOOKS: f32 = 0.2;
    let comes = (ball - played.path.at(c.arrive - LOOKS)).with_y(0.0) / LOOKS;
    let run = (flat - c.from) / (c.arrive - c.start).max(0.1);
    let caught = matches!(played.outcome, Outcome::Out(Dismissal::Caught { .. }));
    let (pace, line) = (comes.length(), comes.normalize_or_zero());
    let behind = !caught && (pace < STOPPED || run.dot(line) > 0.7 * pace);
    let way = if behind && run.length() > 0.5 {
        run.normalize()
    } else {
        (-line).normalize_or(Vec3::NEG_Z)
    };
    // Overhead, the hands go up rather than out; low, they go down by
    // the toes.
    let out = ARMS * (1.0 - smooth((ball.y - 1.5) / 0.8)) + 0.0 - 0.1 * low(ball);
    (ball, flat - way * out, way)
}

/// How far a fielder stoops for a ball this low: 0 at the chest, 1 at the
/// shins.
fn low(ball: Vec3) -> f32 {
    1.0 - smooth((ball.y - 0.3) / 0.9)
}

/// How high a standing fielder's hands reach overhead.
const OVERHEAD: f32 = 1.85;

/// How far off the ground a fielder is at `t`, leaping for a ball taken
/// higher than they reach: up to it as it comes, and down again.
fn leap(c: &Chase, ball: Vec3, t: f32) -> f32 {
    let peak = (ball.y - OVERHEAD).max(0.0);
    let u = (t - c.arrive) / 0.35;
    peak * (1.0 - u * u).max(0.0)
}

/// Where the ball is once a fielder has it: in their hands, lifted over
/// their head if it was a catch, to the chest for the throw if not.
pub fn held(played: &Played, t: f32) -> Option<Vec3> {
    if played.bat.or(played.pads).or(played.stumps).is_none() {
        let (takes, ball) = behind_the_stumps(&played.delivery);
        return (t >= takes).then(|| gathered(&played.delivery, ball, t - takes));
    }
    let c = going(played)?;
    if matches!(played.outcome, Outcome::Four | Outcome::Six) || t < c.arrive {
        return None;
    }
    let (ball, stand, way) = taking(&c, played);
    // Down with them from a leap.
    let ball = ball - Vec3::Y * (leap(&c, ball, c.arrive) - leap(&c, ball, t));
    if let Some(throw) = played.thrown() {
        let since = t - throw.released;
        let hand = |t| throwing_hand(&chasing(c.by, &c, played, t));
        if since >= 0.0 {
            // Let go of once the wicket is down.
            let down = played.run_out_at().map_or(0.0, |(at, _)| t - at);
            let drop = 4.9 * down.max(0.0).powi(2);
            // Out of the hand, wherever that was, and on to the stumps.
            let left = 1.0 - since / (throw.arrives - throw.released);
            let off = hand(throw.released).map_or(Vec3::ZERO, |h| h - throw.from);
            let p = throw.at(t)
                + off * left.max(0.0)
                + (met_at(played, &throw) - throw.to()) * (1.0 - left).clamp(0.0, 1.0);
            return Some(p.with_y((p.y - drop).max(game::ball::RADIUS)));
        }
        let chest = gathering(&c, played, &throw, t);
        let u = smooth((since - WINDS_UP) / 0.12);
        return Some(match hand(t).filter(|_| u > 0.0) {
            Some(palm) => chest.lerp(palm, u),
            None => chest,
        });
    }
    let caught = matches!(played.outcome, Outcome::Out(_));
    let up = if caught {
        stand + way * 0.15 + Vec3::Y * 1.95
    } else {
        stand + way * 0.35 + Vec3::Y * 1.3
    };
    Some(ball.lerp(up, smooth((t - c.arrive - 0.35) / 0.45)))
}

/// Where the ball is as it is brought up from the ground at `t`, before it is
/// taken back to `throw`.
fn gathering(c: &Chase, played: &Played, throw: &Throw, t: f32) -> Vec3 {
    let (ball, stand, way) = taking(c, played);
    let ready = stand + way * 0.3 + Vec3::Y * 1.3;
    let time = (throw.released + WINDS_UP - c.arrive).max(0.1);
    ball.lerp(ready, smooth((t - c.arrive) / time))
}

/// Where a ball in the right hand of `f` is.
fn throwing_hand(f: &Figure) -> Option<Vec3> {
    let at = |j| figure::joint(f, j).map(|a| Vec3::from(a.translation));
    let (wrist, elbow) = (at(Joint::RightHand)?, at(Joint::RightElbow)?);
    Some(wrist + (wrist - elbow).normalize_or_zero() * 0.09)
}

/// How long before the ball comes a fielder begins to turn to it.
const SQUARES_UP: f32 = 0.6;

/// When a throw begins, from its release.
const WINDS_UP: f32 = -0.5;

/// A fielder running to where they take the ball, hands to it there.
fn chasing(n: usize, c: &Chase, played: &Played, t: f32) -> Figure {
    let (ball, stand, way) = taking(c, played);
    let time = (c.arrive - c.start).max(0.05);
    let dist = c.from.distance(stand);
    let (gone, speed, pace) = running(dist, time, GET_GOING, t - c.start);
    let feet = c.from + (stand - c.from).normalize_or_zero() * gone + Vec3::Y * leap(c, ball, t);
    // Along their run, then round to the ball as it comes.
    let along = if dist > 1.0 {
        facing_to(c.from, stand)
    } else {
        facing_to(Vec3::ZERO, way)
    };
    let round = (facing_to(Vec3::ZERO, way) - along + PI).rem_euclid(2.0 * PI) - PI;
    let yaw = along + round * smooth((t - c.arrive + SQUARES_UP) / (SQUARES_UP - 0.15));
    let mut f = person(
        n + 2,
        feet,
        yaw,
        Pose {
            phase: (SQUARE + (gone - dist) * strides(pace.max(1.0))).rem_euclid(1.0),
            speed,
            clock: t,
            ..Pose::default()
        },
    );
    // Hands go to where the ball will be, then stay on it, until it is let go
    // toward the stumps.
    let thrown = played.thrown();
    let at = match &thrown {
        Some(throw) if t >= c.arrive => gathering(c, played, throw, t),
        Some(_) => ball,
        None => held(played, t).unwrap_or(ball),
    };
    let ready = smooth((t - c.arrive + 0.5) / 0.3);
    if let Some(throw) = &thrown {
        let since = t - throw.released;
        let d = (facing_to(stand, throw.to()) - f.yaw + PI).rem_euclid(2.0 * PI) - PI;
        f.yaw += d * smooth((since + 0.65) / 0.4);
    }
    // Stooping only once the hands are there and the legs are slowing.
    let stoop = smooth((t - c.arrive + 0.2) / 0.2);
    let side = Vec3::new(way.z, 0.0, -way.x) * 0.07;
    let low = low(at);
    f.pose.hands = reaching(
        &f,
        Some(at + side),
        Some(at - side),
        Reach {
            lean: 1.2 * low,
            crouch: 0.6 * low * stoop,
            weight: ready,
            ..Reach::default()
        },
    );
    if let Some(since) = thrown.map(|w| t - w.released).filter(|&s| s > WINDS_UP) {
        let (feet, gathered) = (f.feet, f.pose.hands);
        motion::throw(&mut f, since);
        let u = smooth((since - WINDS_UP) / 0.16);
        f.feet = feet.lerp(f.feet, u);
        f.pose.hands = between(gathered, f.pose.hands, u);
    }
    f
}

/// `f` turned `turn` of the way round to face `ball`; less while still
/// running, so no one slides sideways.
fn watching(mut f: Figure, ball: Vec3, turn: f32) -> Figure {
    let flat = Vec3::new(ball.x, 0.0, ball.z);
    if flat.distance(Vec3::new(f.feet.x, 0.0, f.feet.z)) < 0.5 {
        return f;
    }
    let turn = turn * (1.0 - smooth((f.pose.speed - 0.5) / 2.0));
    let to = facing_to(f.feet, flat);
    let d = (to - f.yaw + PI).rem_euclid(2.0 * PI) - PI;
    f.yaw += d * turn;
    f
}

/// A fielder sprinting after a ball that beats them to the rope: along
/// their line to cut it off, then pulling up to watch it go.
fn after(n: usize, c: &Chase, played: &Played, t: f32) -> Figure {
    let time = (c.arrive - c.start).max(0.05);
    let dist = c.from.distance(c.to);
    let (gone, speed, pace) = running(dist, time, GET_GOING, t - c.start);
    let f = person(
        n + 2,
        c.from + (c.to - c.from).normalize_or_zero() * gone,
        facing_to(c.from, c.to),
        Pose {
            phase: (SQUARE + (gone - dist) * strides(pace.max(1.0))).rem_euclid(1.0),
            speed,
            clock: t,
            ..Pose::default()
        },
    );
    let since = (t - c.arrive).max(0.0);
    watching(f, played.path.at(t), smooth(since / 0.4))
}

fn cheer(mut f: Figure, since: f32) -> Figure {
    let u = smooth(since / 0.3);
    f.pose.hands = between(f.pose.hands, Hands::Free, u);
    f.feet.y *= 1.0 - u;
    f.pose.act = Some(Acting {
        act: Act::Cheer,
        seconds: since,
        weight: u,
    });
    f
}

const UMPIRE_AT: Vec3 = Vec3::new(0.45, 0.0, 21.6);

/// Where the umpire stands for `d`.
pub fn umpire_at(d: &Delivery) -> Vec3 {
    UMPIRE_AT * Vec3::new(clear_of(d), 1.0, 1.0)
}

/// One of those who change sides with the bowler, by how far from the middle
/// each stands on the side of `Action::lane`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Crosses {
    Bowler,
    Umpire,
    NonStriker,
}

/// `f`, one `who` stands where `d` has them, as they are on their way `across`
/// to there, turned the way they walk if they `turn`.
pub fn crossing(f: &mut Figure, who: Crosses, d: &Delivery, across: &Across, turn: bool) {
    let lane = d.action.lane();
    if across.is_there(lane) {
        return;
    }
    let wide = match who {
        Crosses::Bowler => RUNS_IN,
        Crosses::Umpire => -UMPIRE_AT.x,
        Crosses::NonStriker => -NON_STRIKER_AT.x,
    };
    f.feet.x += wide * (across.at - lane);
    let going = wide * across.going;
    let u = smooth(across.going.abs() / 1.2);
    if turn {
        let off = facing_to(Vec3::ZERO, Vec3::X * going) - f.yaw;
        f.yaw += ((off + PI).rem_euclid(2.0 * PI) - PI) * u;
    }
    f.pose.speed = going.abs();
    f.pose.phase += across.gone * wide.abs() * strides(1.3);
    f.pose.hands = between(f.pose.hands, Hands::Free, u);
}

/// Behind the popping crease at the bowler's end.
const NON_STRIKER_AT: Vec3 = Vec3::new(1.1, 0.0, PITCH - POPPING + 0.3);

/// Seconds after the ball is dead that the umpire gives a decision, and takes
/// to raise an arm.
pub const DECIDES: f32 = 0.35;
const RAISES: f32 = 0.45;

/// Seconds a four's arm takes to sweep across the chest and back.
const SWEEPS: f32 = 1.1;

/// One arm swept across the chest, the hand open, for a four, and the other
/// behind the back.
fn sweeping(mut f: Figure, since: f32) -> Figure {
    let weight = smooth(since / RAISES);
    if weight == 0.0 {
        return f;
    }
    // Held at the start of this clip the hand is open and flat, its back to
    // whoever is watching. In others it is a fist, or turned palm up.
    f.pose.act = Some(Acting {
        act: Act::Dance,
        seconds: 0.0,
        weight,
    });
    let across = (since * 2.0 * PI / SWEEPS).cos();
    let sweep = Hands::Reach(Reach {
        right: Some(Vec3::new(0.05 - 0.5 * across, -0.12, 0.72 - 0.1 * across)),
        right_elbow: Vec3::new(-1.0, -0.1, 0.0),
        left: Some(BEHIND_THE_BACK),
        weight: 1.0,
        ..Reach::default()
    });
    f.pose.hands = between(f.pose.hands, sweep, weight);
    f
}

/// One arm up for out, both for a six, and one across for a four.
fn signalling(mut f: Figure, outcome: Outcome, since: f32) -> Figure {
    let both = match outcome {
        Outcome::Six => true,
        Outcome::Out(_) => false,
        Outcome::Four => return sweeping(f, since),
        _ => return f,
    };
    let weight = smooth(since / RAISES);
    if weight == 0.0 {
        return f;
    }
    let outward = Quat::from_rotation_y(f.yaw) * Vec3::X;
    // The wrist straight up over the shoulder, a little out from the head.
    f.pose.act = Some(Acting {
        act: if both { Act::Talk } else { Act::Reach },
        seconds: since.max(0.0),
        weight,
    });
    let up = |joint, side: f32| {
        let shoulder = Vec3::from(figure::joint(&f, joint)?.translation);
        Some(shoulder + Vec3::Y * 0.6 + outward * side * 0.06)
    };
    let left = up(Joint::LeftShoulder, 1.0).filter(|_| both);
    let right = up(Joint::RightShoulder, -1.0);
    let signal = reaching(
        &f,
        left,
        right,
        Reach {
            weight: 1.0,
            ..Reach::default()
        },
    );
    f.pose.hands = between(f.pose.hands, other_down(signal), weight);
    f
}

/// `signal` with the left hand down by the side, if it has no part in it.
fn other_down(mut signal: Hands) -> Hands {
    if let Hands::Reach(reach) = &mut signal {
        reach.left = reach.left.or(Some(BY_THE_SIDE));
    }
    signal
}

/// The left wrist at the small of the back, in arm lengths from its shoulder.
const BEHIND_THE_BACK: Vec3 = Vec3::new(-0.25, -0.72, -0.42);

/// The left wrist hanging, in arm lengths from its shoulder.
const BY_THE_SIDE: Vec3 = Vec3::new(0.12, -0.95, 0.05);

/// An arm held straight out to the side for a no-ball, or both for a wide.
fn held_out(mut f: Figure, one: bool, weight: f32) -> Figure {
    if weight == 0.0 {
        return f;
    }
    let outward = Quat::from_rotation_y(f.yaw) * Vec3::X;
    let out = |joint, side: f32| {
        let shoulder = Vec3::from(figure::joint(&f, joint)?.translation);
        Some(shoulder + outward * side * 0.6)
    };
    let left = out(Joint::LeftShoulder, 1.0).filter(|_| !one);
    let right = out(Joint::RightShoulder, -1.0);
    let signal = reaching(
        &f,
        left,
        right,
        Reach {
            weight: 1.0,
            ..Reach::default()
        },
    );
    f.pose.hands = between(f.pose.hands, other_down(signal), weight);
    f
}

fn umpire(clear: f32, played: Option<&Played>, t: f32) -> Figure {
    let mut f = person(
        4,
        UMPIRE_AT * Vec3::new(clear, 1.0, 1.0),
        PI,
        Pose {
            clock: t,
            ..Pose::default()
        },
    );
    f.paint.top = [0.97, 0.97, 0.97];
    f.paint.bottom = [0.08, 0.08, 0.1];
    f.paint.shoes = [0.05; 3];
    f.paint.cut.sleeve = 2.0;
    motion::umpire(&mut f, t);
    match played {
        // A no-ball is called as it is bowled.
        Some(p) if p.extra == Some(Extra::NoBall) && t < p.dead + DECIDES => held_out(
            f,
            true,
            smooth((t - 0.2) / RAISES) * smooth((2.4 - t) / RAISES),
        ),
        Some(p) => {
            let since = t - p.dead - DECIDES;
            match p.extra {
                Some(extra)
                    if !matches!(p.outcome, Outcome::Four | Outcome::Six | Outcome::Out(_)) =>
                {
                    held_out(f, extra == Extra::NoBall, smooth(since / RAISES))
                }
                _ => signalling(f, p.outcome, since),
            }
        }
        None => f,
    }
}

/// Just over `f`'s head.
pub fn overhead(f: &Figure) -> Vec3 {
    figure::joint(f, Joint::Head).map_or(f.feet + Vec3::Y * 2.0, |head| {
        Vec3::from(head.translation) + Vec3::Y * 0.4
    })
}

/// The non-striker, waiting in their ground until they are called.
fn non_striker(look: Look, clear: f32, t: f32) -> Figure {
    let mut f = padded(
        look,
        NON_STRIKER_AT * Vec3::new(clear, 1.0, 1.0),
        PI,
        Pose {
            phase: SQUARE,
            clock: t,
            ..Pose::default()
        },
    );
    motion::stand(&mut f, t);
    f
}

/// `f`'s gloves, the left then the right, each lined up with its arm round a
/// handle at a point and running a way toward the blade.
fn gloves(f: &Figure, holds: [(Vec3, Vec3); 2]) -> [Placed; 2] {
    let shoulders = [Joint::LeftShoulder, Joint::RightShoulder];
    std::array::from_fn(|i| {
        let (at, along) = holds[i];
        let y = along.normalize_or(Vec3::NEG_Y);
        let shoulder =
            figure::joint(f, shoulders[i]).map_or(at + Vec3::Y, |a| a.translation.into());
        let z = (shoulder - at)
            .reject_from_normalized(y)
            .normalize_or(y.any_orthonormal_vector());
        let turn = Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z));
        Placed::held(art::GLOVES[i], at, turn)
    })
}

/// The glove cuffs bridge the wrist joints to the gloves on the handle.
pub fn cuffs(out: &mut Vec<Instance>, f: &Figure, gloves: &[Placed; 2]) {
    let [left, right] = glove_wrists(gloves);
    for (joint, end) in [(Joint::LeftElbow, left), (Joint::RightElbow, right)] {
        let Some(joint) = figure::joint(f, joint) else {
            continue;
        };
        let elbow = Vec3::from(joint.translation);
        let back = (elbow - end).normalize_or(Vec3::NEG_Z);
        let palm = end - back * 0.004;
        let wrist = end + back * 0.055;
        out.push(along(
            Shape::Cylinder,
            palm,
            wrist,
            0.108,
            WHITE,
            Material::Fabric,
        ));
        out.push(along(
            Shape::Cylinder,
            wrist - back * 0.041,
            wrist + back * 0.005,
            0.117,
            f.paint.bottom,
            Material::Fabric,
        ));
        for offset in [0.004, 0.031] {
            out.push(along(
                Shape::Cylinder,
                wrist - back * offset,
                wrist - back * (offset + 0.005),
                0.119,
                f.paint.top,
                Material::Fabric,
            ));
        }
    }
}

/// The ankle joint's local Y points down the instep, about 27 degrees
/// below the sole. Undo that pitch so the shoe rolls with the foot.
fn shoes(out: &mut Vec<Instance>, f: &Figure) {
    if f.outfit == Outfit::Arms {
        return;
    }
    for foot in [Joint::LeftFoot, Joint::RightFoot] {
        let Some(joint) = figure::joint(f, foot) else {
            continue;
        };
        let (_, rotation, ankle) = joint.to_scale_rotation_translation();
        let turn = rotation * Quat::from_rotation_x(-0.465 - FRAC_PI_2);
        let axes = [turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z];
        let mut piece = |shape, y, z, size, color| {
            out.push(oriented(
                shape,
                ankle + turn * Vec3::new(0., y, z),
                axes,
                size,
                color,
                Material::Fabric,
            ));
        };
        piece(
            Shape::Rounded,
            -0.061,
            0.057,
            Vec3::new(0.117, 0.025, 0.286),
            f.paint.bottom,
        );
        piece(
            Shape::Sphere,
            -0.038,
            0.064,
            Vec3::new(0.13, 0.083, 0.3),
            f.paint.shoes,
        );
        piece(
            Shape::Sphere,
            -0.008,
            0.022,
            Vec3::new(0.122, 0.115, 0.209),
            f.paint.shoes,
        );
    }
}

/// Trim at the sleeve hems and a ribbed collar. Each piece follows
/// the joint it is sewn around, even when the bowler raises an arm.
fn jersey(out: &mut Vec<Instance>, f: &Figure) {
    if f.outfit == Outfit::Arms {
        return;
    }
    let trim = f.paint.bottom;
    for (shoulder, elbow) in [
        (Joint::LeftShoulder, Joint::LeftElbow),
        (Joint::RightShoulder, Joint::RightElbow),
    ] {
        let (Some(a), Some(b)) = (figure::joint(f, shoulder), figure::joint(f, elbow)) else {
            continue;
        };
        let p = |u| Vec3::from(a.translation.lerp(b.translation, u));
        out.push(along(
            Shape::Cylinder,
            p(0.49),
            p(0.66),
            0.098 * LIMBS,
            f.paint.top,
            Material::Fabric,
        ));
        out.push(along(
            Shape::Cylinder,
            p(0.59),
            p(0.64),
            0.1 * LIMBS,
            trim,
            Material::Fabric,
        ));
    }
    if let Some(chest) = figure::joint(f, Joint::Chest) {
        let (_, turn, origin) = chest.to_scale_rotation_translation();
        let collar = origin + turn * Vec3::new(0., 0.219, -0.033);
        out.push(oriented(
            Shape::Ring,
            collar,
            [turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z],
            Vec3::new(0.165, 0.275, 0.157),
            trim,
            Material::Fabric,
        ));
    }
}

fn cap(out: &mut Vec<Instance>, f: &Figure) {
    let Some(head) = figure::joint(f, Joint::Head) else {
        return;
    };
    let (_, tilt, neck) = head.to_scale_rotation_translation();
    let turn = tilt * Quat::from_rotation_x(-0.25);
    let origin = neck + turn * Vec3::new(0., 0.004, 0.035);
    let axes = [turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z];
    // Over long hair it is a looser fit.
    let fit = if f.paint.hairdo == LONG { 1.07 } else { 1.0 };
    let mut piece = |shape, y, z, size: Vec3, color| {
        out.push(oriented(
            shape,
            origin + turn * Vec3::new(0., y, z),
            axes,
            size * fit,
            color,
            Material::Fabric,
        ));
    };
    piece(
        Shape::Sphere,
        0.145,
        -0.012,
        Vec3::new(0.232, 0.151, 0.247),
        f.paint.top,
    );
    piece(
        Shape::Cylinder,
        0.123,
        -0.012,
        Vec3::new(0.225, 0.045, 0.241),
        f.paint.top,
    );
    piece(
        Shape::Sphere,
        0.099,
        0.112,
        Vec3::new(0.19, 0.019, 0.176),
        f.paint.bottom,
    );
}

/// What the figures carry: the non-striker's bat, the keeper's gloves,
/// the umpire's hat; and into `models`, the non-striker's gloves.
pub fn carried(
    figures: &[Figure],
    keeper: Option<usize>,
    models: &mut Vec<Placed>,
) -> Vec<Instance> {
    let mut out = Vec::new();
    let at = |f: &Figure, j: Joint| figure::joint(f, j).map(|a| Vec3::from(a.translation));
    // Fielders, then the bowler without a cap, the umpire and non-striker.
    let fielding = &figures[..figures.len().saturating_sub(2)];
    for (i, f) in fielding.iter().enumerate() {
        shoes(&mut out, f);
        jersey(&mut out, f);
        if i + 1 < fielding.len() {
            cap(&mut out, f);
        }
    }
    if let Some(ns) = figures.last()
        && let (Some(free), Some(hand)) = (at(ns, Joint::LeftHand), at(ns, Joint::RightHand))
    {
        tied_hair(&mut out, ns);
        // Hanging while they wait, up out of the way as they run.
        let still = BatPose {
            grip: hand,
            along: Vec3::new(0.25, -0.9, -0.3),
            face: Vec3::NEG_Z,
        };
        let pose = bat_carried(ns).map_or(still, |c| still.toward(&c, smooth(ns.pose.speed / 3.0)));
        out.extend(bat(&pose));
        let ahead = Quat::from_rotation_y(ns.yaw) * Vec3::Z;
        models.extend(gloves(ns, [(free, ahead), (hand, pose.along)]));
    }
    if let Some(ump) = figures.get(figures.len().wrapping_sub(2))
        && let Some(head) = at(ump, Joint::Head)
    {
        shoes(&mut out, ump);
        let top = head + Vec3::Y * 0.168 + Quat::from_rotation_y(ump.yaw) * Vec3::Z * 0.039;
        out.push(
            Instance::new(
                Shape::Cylinder,
                top,
                Vec3::new(0.245, 0.11, 0.266),
                0.0,
                [0.96; 3],
            )
            .with_material(Material::Fabric),
        );
        out.push(
            Instance::new(
                Shape::Cylinder,
                top - Vec3::Y * 0.05,
                Vec3::new(0.4, 0.012, 0.4),
                0.0,
                [0.96; 3],
            )
            .with_material(Material::Fabric),
        );
        out.push(Instance::new(
            Shape::Cylinder,
            top - Vec3::Y * 0.026,
            Vec3::new(0.248, 0.029, 0.269),
            0.,
            ump.paint.bottom,
        ));
    }
    if let Some(k) = keeper.and_then(|k| figures.get(k)) {
        for hand in [Joint::LeftHand, Joint::RightHand] {
            glove(&mut out, k, hand);
        }
    }
    out
}

/// A keeper's glove on `hand`.
fn glove(out: &mut Vec<Instance>, f: &Figure, hand: Joint) {
    let Some(joint) = figure::joint(f, hand) else {
        return;
    };
    let (_, turn, wrist) = joint.to_scale_rotation_translation();
    let axes = [turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z];
    out.push(
        oriented(
            Shape::Rounded,
            wrist + axes[1] * 0.067,
            axes,
            Vec3::new(0.132, 0.183, 0.10),
            WHITE,
            Material::Fabric,
        )
        .with_surface(art::surface::GLOVE),
    );
    out.push(along(
        Shape::Cylinder,
        wrist - axes[1] * 0.062,
        wrist,
        0.123,
        f.paint.bottom,
        Material::Fabric,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swing;
    use game::delivery::Action;
    use game::difficulty::Difficulty;
    use game::innings::Innings;
    use game::shot::{self, Key, Shot};

    #[test]
    fn the_umpire_raises_one_hand_for_every_way_out_and_both_for_a_six() {
        art::installed();
        let mut innings = Innings::new(Difficulty::Easy, Hand::Right, 1);
        let d = innings.bowl();
        let mut p = innings.play(&d, Stance::default(), None);
        let ways = [
            Dismissal::Bowled,
            Dismissal::Lbw,
            Dismissal::Caught { by: 3 },
            Dismissal::RunOut { runs: 1 },
        ];
        let all = ways.map(|w| (Outcome::Out(w), 1));
        let rest = [(Outcome::Six, 2), (Outcome::Four, 0), (Outcome::Dot, 0)];
        for (outcome, up) in all.into_iter().chain(rest) {
            p.outcome = outcome;
            let raised = |t: f32| {
                let f = umpire(1.0, Some(&p), t);
                let y = |j| figure::joint(&f, j).unwrap().translation.y;
                let hands = [Joint::LeftHand, Joint::RightHand];
                hands
                    .iter()
                    .filter(|&&j| y(j) > y(Joint::Head) + 0.15)
                    .count()
            };
            assert_eq!(raised(p.dead), 0, "{outcome:?}: not before it is dead");
            assert_eq!(raised(p.dead + DECIDES + RAISES), up, "{outcome:?}");
        }
    }

    #[test]
    fn the_umpire_sweeps_an_open_hand_across_the_chest_for_a_four() {
        art::installed();
        let mut innings = Innings::new(Difficulty::Easy, Hand::Right, 1);
        let d = innings.bowl();
        let mut p = innings.play(&d, Stance::default(), None);
        p.outcome = Outcome::Four;
        let hand = |t: f32| {
            let f = umpire(1.0, Some(&p), p.dead + DECIDES + t);
            let at = |j| Vec3::from(figure::joint(&f, j).unwrap().translation);
            let chest = (at(Joint::LeftShoulder) + at(Joint::RightShoulder)) / 2.0;
            (at(Joint::RightHand) - chest, at(Joint::LeftHand) - chest)
        };
        let across: Vec<f32> = (5..15)
            .map(|k| {
                let (right, left) = hand(0.1 * k as f32);
                assert!(right.y.abs() < 0.25 && right.z < -0.2, "{k}: {right}");
                assert!(left.y < -0.3, "{k}: the other stays down, {left}");
                right.x
            })
            .collect();
        let [least, most] = [f32::min, f32::max].map(|f| across.iter().copied().reduce(f).unwrap());
        assert!(least < -0.1 && most > 0.1, "from {least} to {most}");
    }

    #[test]
    fn a_fielder_takes_the_ball_facing_where_it_comes_from() {
        art::installed();
        let (mut caught, mut stopped, mut followed) = (0, 0, 0);
        for seed in 0..1500 {
            let mut innings = Innings::new(Difficulty::Medium, Hand::Right, seed);
            let d = innings.bowl();
            let stance = Stance::new(Hand::Right);
            let Some((ideal, _)) = shot::ideal(&d.flight, &stance) else {
                continue;
            };
            let shot = Shot {
                how: game::shot::Manner::FULL,
                key: Key::ALL[seed as usize % 2],
                soft: false,
                pressed: ideal - 0.04 * (seed % 5) as f32,
            };
            let p = innings.play(&d, stance, Some(shot));
            let Some(c) = going(&p).filter(|_| !matches!(p.outcome, Outcome::Four | Outcome::Six))
            else {
                continue;
            };
            let f = chasing(c.by, &c, &p, c.arrive);
            let ahead = Quat::from_rotation_y(f.yaw) * Vec3::Z;
            let comes = (p.path.at(c.arrive - 0.2) - p.path.at(c.arrive)).with_y(0.0) / 0.2;
            let faces = ahead.dot(comes.normalize_or_zero()) > 0.95;
            if matches!(p.outcome, Outcome::Out(Dismissal::Caught { .. })) {
                assert!(faces, "{seed}: caught looking away");
                caught += 1;
            } else if comes.length() > SPRINT * 1.5 {
                // Too fast to have been run down from behind.
                assert!(faces, "{seed}: stopped looking away");
                stopped += 1;
            } else if !faces {
                followed += 1;
            }
        }
        assert!(caught > 20 && stopped > 100, "{caught} {stopped}");
        println!("{caught} caught, {stopped} stopped, {followed} picked up from behind");
    }

    /// Balls hit and thrown in, run on `calls` times as soon as can be.
    fn thrown_in(calls: usize) -> Vec<Played> {
        (0..600)
            .filter_map(|seed| {
                let mut innings = Innings::new(Default::default(), Hand::Right, seed);
                let d = innings.bowl();
                let stance = Stance::new(Hand::Right);
                let (ideal, _) = shot::ideal(&d.flight, &stance)?;
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::ALL[seed as usize % 2],
                    soft: false,
                    pressed: ideal - 0.04 * (seed % 5) as f32,
                };
                let mut p = innings.play(&d, stance, Some(shot));
                let mut at = Vec::new();
                for _ in 0..calls {
                    let last = p.legs.last().map(|l| l.halfway() + 0.01);
                    at.push(last.unwrap_or(p.bat? + 0.4));
                    innings.call(&mut p, &at);
                }
                p.throw.is_some().then_some(p)
            })
            .collect()
    }

    #[test]
    fn the_batter_watches_the_ball_they_hit_wherever_it_goes() {
        art::installed();
        let mut behind = [0; 2];
        for seed in 0..120 {
            let hand = [Hand::Right, Hand::Left][seed as usize % 2];
            let mut innings = Innings::new(Default::default(), hand, seed);
            let d = innings.bowl();
            let stance = Stance::new(hand);
            let Some((ideal, _)) = shot::ideal(&d.flight, &stance) else {
                continue;
            };
            let shot = Shot {
                how: game::shot::Manner::FULL,
                key: Key::ALL[seed as usize / 2 % Key::ALL.len()],
                soft: false,
                pressed: ideal - 0.05 * (seed % 7) as f32,
            };
            let p = innings.play(&d, stance, Some(shot));
            let (Some(hit), Some(stroked)) = (p.bat, p.stroked) else {
                continue;
            };
            let met = stroked.hit.map(|h| (h.point, h.at));
            let seen = |t: f32| {
                let shot = Some((shot, stroked.stroke));
                let (mut pose, body) =
                    crate::swing::play(&stance, shot, met, Default::default(), t);
                let mut f = batter(Look::OPENERS[0], &stance, &pose, &body);
                watches_the_shot(&mut f, &mut pose, hand, &p, t);
                let at = |j| Vec3::from(figure::joint(&f, j).unwrap().translation);
                let Hands::Reach(reach) = f.pose.hands else {
                    panic!("a bat held")
                };
                // The hands are still on the bat.
                let gloves = glove_wrists(&grip(&f, &pose, hand));
                let off = at(Joint::LeftHand).distance(gloves[0]);
                let feet = [at(Joint::LeftFoot), at(Joint::RightFoot)];
                (f, f.yaw + reach.look.expect("looks"), feet, off)
            };
            let around = |a: f32| (a + PI).rem_euclid(2.0 * PI) - PI;
            let end = p.throw.map(|t| t.released).or(p.live).unwrap_or(p.dead);
            let mut was = seen(hit);
            let mut t = hit;
            while t < end.min(hit + 2.0) {
                t += 1.0 / 60.0;
                let now = seen(t);
                let turned = around(now.1 - was.1).abs();
                assert!(
                    turned < 0.3,
                    "{seed}: the head snaps {turned} at {}",
                    t - hit
                );
                for k in 0..2 {
                    let slid = now.2[k].distance(was.2[k]);
                    assert!(slid < 0.12, "{seed}: a foot jumps {slid} at {}", t - hit);
                }
                was = now;
                let ball = ball_at(&p, t);
                let far = (ball - now.0.feet).with_y(0.0).length();
                if t > hit + 1.5 && far > 3.0 {
                    let off = around(facing_to(now.0.feet, ball) - now.1).abs();
                    assert!(
                        off < 0.35,
                        "{seed}: looks {off} off the ball at {}",
                        t - hit
                    );
                    assert!(now.3 < 0.12, "{seed}: off the bat by {}", now.3);
                }
            }
            behind[usize::from(hand == Hand::Left)] += usize::from(ball_at(&p, end).z < -5.0);
        }
        assert!(behind.iter().all(|&n| n > 3), "{behind:?}");
    }

    /// How far each batter running in `p` is past the crease at `end`, by the
    /// bat they reach out with, at `t`.
    fn past(p: &Played, end: End, t: f32) -> f32 {
        let from = |z| Vec3::new(0.0, 0.0, z);
        let k = p.legs.iter().rposition(|l| t >= l.start).expect("they ran");
        // Whoever is on the way there.
        let striker = (end == End::Bowler) == (k % 2 == 0);
        let (n, from) = if striker {
            (Look::OPENERS[0], from(1.17))
        } else {
            (Look::OPENERS[1], from(NON_STRIKER_AT.z))
        };
        let at = between_the_wickets(n, p, from, 1.0, t).feet.z;
        match end {
            End::Striker => POPPING - (at - BAT_AHEAD),
            End::Bowler => at + BAT_AHEAD - (PITCH - POPPING),
        }
    }

    #[test]
    fn batters_running_as_it_goes_for_a_boundary_go_back_to_their_own_ends() {
        art::installed();
        let mut turned_back = 0;
        for seed in 0..200 {
            let mut innings = Innings::new(Default::default(), Hand::Right, seed);
            let d = innings.bowl();
            let stance = Stance::new(Hand::Right);
            let Some((pressed, _)) = shot::ideal(&d.flight, &stance) else {
                continue;
            };
            let shot = Shot {
                how: game::shot::Manner::FULL,
                key: Key::ALL[seed as usize % 2],
                soft: false,
                pressed,
            };
            let mut p = innings.play(&d, stance, Some(shot));
            if !matches!(p.outcome, Outcome::Four | Outcome::Six) {
                continue;
            }
            let bat = p.bat.expect("hit");
            innings.call(&mut p, &[bat + 0.2, bat + 2.0]);
            assert_eq!(innings.crease().facing, 0, "{seed}: the same batter faces");
            let over = p.live.expect("a boundary");
            if p.legs.is_empty() {
                continue;
            }
            for (look, z) in [
                (Look::OPENERS[0], 1.17),
                (Look::OPENERS[1], NON_STRIKER_AT.z),
            ] {
                let from = Vec3::new(1.0, 0.0, z);
                let at = |t: f32| between_the_wickets(look, &p, from, 1.0, t).feet;
                let home = at(over + 15.0).distance(from);
                assert!(home < 0.1, "{seed}: ends {home} from where they began");
                let mut was = at(over - 0.02);
                for k in 0..700 {
                    let now = at(over + 0.02 * k as f32);
                    let far = was.distance(now);
                    assert!(far < 0.2, "{seed}: jumps {far} at {k}");
                    was = now;
                }
            }
            turned_back += 1;
        }
        assert!(turned_back > 10, "{turned_back}");
    }

    #[test]
    fn a_batter_run_out_is_seen_short_and_one_who_makes_it_is_seen_in() {
        let (mut outs, mut made) = ([0; 2], 0);
        for p in (1..4).flat_map(thrown_in) {
            let ran_out = matches!(p.outcome, Outcome::Out(Dismissal::RunOut { .. }));
            let ends = [End::Striker, End::Bowler];
            for l in p.legs.iter().filter(|l| !ran_out || l.end <= p.dead - 0.6) {
                for end in ends {
                    let past = past(&p, end, l.end - 1e-3);
                    assert!(past > -0.05, "{past} past at the end of {l:?}");
                    made += 1;
                }
            }
            if ran_out {
                let (at, end) = p.run_out_at().expect("the wicket is down");
                let short = -past(&p, end, at);
                assert!(short > 0.0, "{short} short, {:?} {:?}", p.legs, p.throw);
                outs[usize::from(end == End::Bowler)] += 1;
            }
        }
        assert!(outs[0] > 5 && outs[1] > 5 && made > 50, "{outs:?} {made}");
    }

    #[test]
    fn the_stumps_stay_up_with_nobody_running_to_them() {
        let direct = |p: &&Played| p.throw.is_some_and(|t| t.aim == Aim::Direct);
        let dots = thrown_in(0);
        assert!(dots.iter().filter(direct).count() > 5);
        assert!(dots.iter().all(|p| p.run_out_at().is_none()));
        let singles = thrown_in(1);
        let home = |p: &&Played| p.throw.is_some_and(|t| p.legs[0].end + 0.5 <= t.arrives);
        let (safe, close): (Vec<_>, Vec<_>) = singles.iter().filter(direct).partition(home);
        assert!(safe.len() > 2 && close.len() > 2);
        assert!(safe.iter().all(|p| p.run_out_at().is_none()));
        assert!(close.iter().all(|p| p.run_out_at().is_some()));
    }

    #[test]
    fn a_throw_is_taken_in_front_of_the_body_by_somebody_who_went_round_the_stumps() {
        art::installed();
        let sides = Sides::drawn(crate::nation::Nation::SouthAfrica, 0);
        let mut ends = [0; 2];
        for calls in 0..3 {
            for p in thrown_in(calls) {
                let Some(throw) = p.thrown().filter(|w| w.aim == Aim::Taken) else {
                    continue;
                };
                let k = (0..11).find(|&k| taker(&p, k).is_some()).expect("a taker");
                let at = |t| others(&p.delivery, Some(&p), sides, Look::OPENERS[1], t)[k];
                let stumps = Vec3::Z * throw.end.z();
                for i in 0..=12 {
                    let feet = at(throw.arrives - 0.1 * i as f32).feet.with_y(0.0);
                    let off = feet.distance(stumps);
                    assert!(off > 0.38, "{calls} {:?}: {off} from the stumps", throw.end);
                }
                let f = at(throw.arrives);
                // Some are still on their way.
                if f.pose.speed > 0.1 {
                    continue;
                }
                let ball = held(&p, throw.arrives).expect("taken") - f.feet;
                let ball = Quat::from_rotation_y(-f.yaw) * ball;
                assert!(
                    ball.z > 0.3 && ball.x.abs() < 0.2,
                    "{calls} {:?}: taken at {ball}",
                    throw.end
                );
                ends[usize::from(throw.end == End::Bowler)] += 1;
            }
        }
        assert!(ends.iter().all(|&n| n > 15), "{ends:?}");
    }

    #[test]
    fn a_throw_with_nobody_running_is_caught_in_both_hands() {
        art::installed();
        let sides = Sides::drawn(crate::nation::Nation::SouthAfrica, 0);
        let mut ends = [0; 2];
        for p in thrown_in(0) {
            let Some(throw) = p.thrown().filter(|w| w.aim == Aim::Taken) else {
                continue;
            };
            let k = (0..11).find(|&k| taker(&p, k).is_some()).expect("a taker");
            // Once they have got there, if they were still on their way.
            let t = throw.arrives + 0.4;
            let f = &others(&p.delivery, Some(&p), sides, Look::OPENERS[1], t)[k];
            let ball = held(&p, t).expect("caught");
            for j in [Joint::LeftHand, Joint::RightHand] {
                let hand = Vec3::from(figure::joint(f, j).unwrap().translation);
                let off = hand.distance(ball);
                assert!(off < 0.2, "{:?}: {off} from {j:?}", throw.end);
            }
            ends[usize::from(throw.end == End::Bowler)] += 1;
        }
        assert!(ends.iter().all(|&n| n > 5), "{ends:?}");
    }

    #[test]
    fn a_throw_leaves_the_hand_over_the_shoulder_and_the_ball_never_jumps() {
        art::installed();
        let mut n = 0;
        for p in thrown_in(0).iter().step_by(6) {
            let (Some(throw), Some(c)) = (p.thrown(), going(p)) else {
                continue;
            };
            n += 1;
            let fielder = |t| chasing(c.by, &c, p, t);
            let at = |f: &Figure, j| Vec3::from(figure::joint(f, j).unwrap().translation);
            for since in [-0.24, -0.1, -0.001] {
                let ball = held(p, throw.released + since).expect("in hand");
                let hand = at(&fielder(throw.released + since), Joint::RightHand);
                assert!(hand.distance(ball) < 0.12, "{since}: {hand} {ball}");
            }
            let f = fielder(throw.released);
            let hand = at(&f, Joint::RightHand);
            assert!(hand.y > at(&f, Joint::RightShoulder).y + 0.3);
            // The elbow is bent as the arm goes back, unlike a bowler's.
            let f = fielder(throw.released - 0.14);
            let [s, e, h] =
                [Joint::RightShoulder, Joint::RightElbow, Joint::RightHand].map(|j| at(&f, j));
            assert!((e - s).angle_between(h - e) > 0.6);
            let mut last = held(p, c.arrive).expect("in hand");
            for k in 1.. {
                let t = c.arrive + k as f32 / 240.0;
                if t > throw.arrives {
                    break;
                }
                let ball = held(p, t).expect("in hand or thrown");
                // As fast as a throw, and no faster.
                assert!(ball.distance(last) < 45.0 / 240.0, "{t}: {last} to {ball}");
                last = ball;
            }
        }
        assert!(n > 10, "{n} throws");
    }

    #[test]
    fn everyone_waiting_stands_with_both_feet_on_the_ground() {
        art::installed();
        let d = Innings::new(Difficulty::Easy, Hand::Right, 1).bowl();
        let sides = Sides::drawn(crate::nation::Nation::SouthAfrica, 0);
        for t in [-6.0, -4.9, -3.3, 0.0, 0.7, 1.5, 2.5] {
            let all = others(&d, None, sides, Look::OPENERS[1], t);
            for (k, f) in all.iter().enumerate() {
                let bowls = d.field.get(k).is_some_and(|f| f.role == Role::Bowler);
                if bowls || f.pose.speed > 0.0 {
                    continue;
                }
                for j in [Joint::LeftFoot, Joint::RightFoot] {
                    let y = figure::joint(f, j).unwrap().translation.y;
                    assert!((0.05..0.13).contains(&y), "{t}: {j:?} at {y}, {}", f.feet);
                }
            }
        }
    }

    #[test]
    fn a_fielder_coming_to_the_stumps_is_not_left_off_the_ground() {
        art::installed();
        let sides = Sides::drawn(crate::nation::Nation::SouthAfrica, 0);
        let mut n = 0;
        for p in thrown_in(0).iter().step_by(6) {
            let Some(k) = (0..11).find(|&k| taker(p, k).is_some()) else {
                continue;
            };
            let set_off = taker(p, k).unwrap().0;
            for since in [GET_GOING, GET_GOING + 0.3] {
                let f = others(
                    &p.delivery,
                    Some(p),
                    sides,
                    Look::OPENERS[1],
                    set_off + since,
                )[k];
                assert!(f.feet.y.abs() < 0.005, "{since}: {}", f.feet);
                n += 1;
            }
        }
        assert!(n > 10, "{n}");
    }

    #[test]
    fn a_thrower_s_front_foot_stays_where_it_lands() {
        art::installed();
        let foot = |since: f32| {
            let mut f = person(3, Vec3::ZERO, 0.0, Pose::default());
            motion::throw(&mut f, since);
            Vec3::from(figure::joint(&f, Joint::LeftFoot).unwrap().translation)
        };
        let landed = foot(-0.15);
        assert!(landed.z > foot(WINDS_UP).z + 0.3, "a stride ahead");
        for k in 0..12 {
            let now = foot(-0.15 + 0.05 * k as f32);
            assert!(now.distance(landed) < 0.05, "{k}: {landed} to {now}");
        }
    }

    #[test]
    fn the_umpire_s_raised_palms_face_the_striker() {
        art::installed();
        let mut innings = Innings::new(Difficulty::Easy, Hand::Right, 1);
        let d = innings.bowl();
        let mut p = innings.play(&d, Stance::default(), None);
        // Across each hand from its back to its palm.
        let (left, right) = ((Joint::LeftHand, Vec3::X), (Joint::RightHand, Vec3::NEG_X));
        for (outcome, raised) in [
            (Outcome::Six, vec![left, right]),
            (Outcome::Out(Dismissal::Lbw), vec![right]),
        ] {
            p.outcome = outcome;
            let f = umpire(1.0, Some(&p), p.dead + DECIDES + RAISES);
            for (joint, palm) in raised {
                let hand = figure::joint(&f, joint).unwrap();
                let palm = hand.transform_vector3(palm).normalize();
                let fingers = hand.transform_vector3(Vec3::Y).normalize();
                assert!(
                    palm.z < -0.9 && fingers.y > 0.9,
                    "{outcome:?} {joint:?}: palm {palm}, fingers {fingers}"
                );
            }
        }
    }

    #[test]
    fn the_bowling_arm_stays_straight_and_releases_from_the_hand() {
        art::installed();
        let actions = [Hand::Right, Hand::Left]
            .into_iter()
            .flat_map(|arm| [false, true].map(|around| Action { arm, around }));
        for (action, kind) in actions.flat_map(|a| [(a, Bowler::Pace), (a, Bowler::Spin)]) {
            for overstep in [0.0, 0.25] {
                let d = bowled(kind, action, overstep);
                let (shoulder, elbow, hand, foot) = match action.arm {
                    Hand::Right => (
                        Joint::RightShoulder,
                        Joint::RightElbow,
                        Joint::RightHand,
                        Joint::LeftFoot,
                    ),
                    Hand::Left => (
                        Joint::LeftShoulder,
                        Joint::LeftElbow,
                        Joint::LeftHand,
                        Joint::RightFoot,
                    ),
                };
                for i in -22..=12 {
                    let t = i as f32 * 0.01;
                    let f = bowler(&d, t);
                    let at = |j| Vec3::from(figure::joint(&f, j).unwrap().translation);
                    let wrist = at(hand);
                    let bend = (at(elbow) - at(shoulder)).angle_between(wrist - at(elbow));
                    assert!(bend.to_degrees() < 10.0, "{kind:?} {action:?} at {t}");
                    if i == 0 {
                        assert!(wrist.y > at(Joint::Head).y);
                        let off = wrist.distance(d.ball.pos);
                        assert!(off < 0.12, "{kind:?} {action:?} {overstep}: {off}");
                        assert!(at(foot).y < 0.11);
                    }
                    if i <= 0 {
                        assert!(wrist.distance(ball_in_hand(&d, t)) < 0.12);
                    }
                }
            }
        }
    }

    /// A ball bowled with `action`, the front foot this far over the line.
    fn bowled(kind: Bowler, action: Action, overstep: f32) -> Delivery {
        let rng = &mut game::rand::Rng::new(1);
        let mut d = Delivery::bowl(rng, Difficulty::Easy, kind, Hand::Right);
        d.ball.pos = game::delivery::release(kind, action) - Vec3::Z * overstep;
        (d.action, d.overstep) = (action, overstep);
        d
    }

    #[test]
    fn nobody_stands_in_the_way_of_the_bowler() {
        art::installed();
        for arm in [Hand::Right, Hand::Left] {
            for around in [false, true] {
                for kind in [Bowler::Pace, Bowler::Spin] {
                    let d = bowled(kind, Action { arm, around }, 0.0);
                    let sides = Sides::drawn(Default::default(), 0);
                    for i in -300..=0 {
                        let t = i as f32 * 0.01;
                        let at = bowler(&d, t).feet;
                        let people = others(&d, None, sides, Look::OPENERS[1], t);
                        for f in &people[people.len() - 2..] {
                            let gap = (f.feet - at).with_y(0.0).length();
                            assert!(gap > 0.9, "{arm:?} {around} {kind:?} at {t}: {gap}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn first_person_arms_move_with_the_stance() {
        art::installed();
        for hand in [Hand::Left, Hand::Right] {
            let start = Stance::new(hand);
            let mut step = start;
            step.nudge(2, 3);
            let arms = |s: &Stance| {
                let (pose, body) = swing::play_within(s, None, None, swing::Backlift::Timed, -1.5);
                let f = batter_within(Look::OPENERS[0], s, &pose, &body);
                [
                    Joint::LeftElbow,
                    Joint::RightElbow,
                    Joint::LeftHand,
                    Joint::RightHand,
                ]
                .map(|j| Vec3::from(figure::joint(&f, j).unwrap().translation) - s.eyes())
            };
            for (before, after) in arms(&start).into_iter().zip(arms(&step)) {
                assert!(before.abs_diff_eq(after, 1e-5));
            }
        }
    }

    #[test]
    fn standing_shoes_rest_flat_on_the_outfield() {
        art::installed();
        let f = person(0, Vec3::ZERO, PI, Pose::default());
        let mut kit = Vec::new();
        shoes(&mut kit, &f);
        let soles: Vec<_> = kit.iter().filter(|i| i.shape == Shape::Rounded).collect();
        assert_eq!(soles.len(), 2);
        for sole in soles {
            let up = sole.model.y_axis.truncate().normalize();
            assert!(up.dot(Vec3::Y) > 0.99);
            let heel = sole.model.transform_point3(Vec3::new(0., -0.5, -0.4));
            assert!(heel.y.abs() < 0.02, "{heel}");
        }
    }

    /// Balls skied off the bat and caught out in the field.
    fn catches() -> Vec<Played> {
        let mut out = Vec::new();
        for seed in 0..400 {
            let mut innings = Innings::new(Default::default(), Hand::Right, seed);
            let d = innings.bowl();
            let stance = Stance::new(Hand::Right);
            let Some((ideal, _)) = shot::ideal(&d.flight, &stance) else {
                continue;
            };
            let shot = Shot {
                how: game::shot::Manner::FULL,
                key: Key::ALL[seed as usize % 2],
                soft: false,
                pressed: ideal - 0.32,
            };
            let p = innings.play(&d, stance, Some(shot));
            if matches!(p.outcome, Outcome::Out(Dismissal::Caught { by }) if by != 0) {
                out.push(p);
            }
        }
        out
    }

    /// How near `p` comes to the segment from `a` to `b`.
    fn off_segment(p: Vec3, a: Vec3, b: Vec3) -> f32 {
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        p.distance(a + ab * t)
    }

    #[test]
    fn no_stroke_swings_the_bat_through_the_batter() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for stroke in shot::Stroke::ALL {
                let spec = stroke.spec();
                let mid = spec.bat[1];
                let met = stance.place(Vec3::new(mid.x, mid.y, spec.contact_z));
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                for k in 0..=60 {
                    let t = 0.1 + k as f32 * 0.025;
                    let (pose, body) = swing::play(
                        &stance,
                        Some((shot, stroke)),
                        Some((met, 0.6)),
                        swing::Backlift::Timed,
                        t,
                    );
                    let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                    let at = |j| -> Vec3 { figure::joint(&f, j).unwrap().translation.into() };
                    let (hips, chest, head) = (at(Joint::Hips), at(Joint::Chest), at(Joint::Head));
                    for i in 2..=10 {
                        let p = pose.grip + pose.along.normalize() * (0.085 * i as f32);
                        let near = off_segment(p, hips, chest).min(off_segment(p, chest, head));
                        assert!(
                            near > 0.14,
                            "{hand:?} {stroke:?} at {t:.3}: the bat {:.2} down is {near:.2} from the spine",
                            0.085 * i as f32
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_ball_is_seen_from_behind_as_the_bat_meets_it() {
        art::installed();
        let eye = crate::camera::behind(1.6).eye;
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for stroke in shot::Stroke::ALL {
                // A sweep is played low in front of the body.
                if stroke == shot::Stroke::Sweep {
                    continue;
                }
                let met = stance.place(swing::sweet(stroke));
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let (pose, body) = swing::play(
                    &stance,
                    Some((shot, stroke)),
                    Some((met, 0.6)),
                    swing::Backlift::Timed,
                    0.6,
                );
                let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                let at = |j| -> Vec3 { figure::joint(&f, j).unwrap().translation.into() };
                for (a, b, thick) in [
                    (Joint::Hips, Joint::Chest, 0.2),
                    (Joint::Chest, Joint::Head, 0.15),
                    (Joint::LeftKnee, Joint::LeftFoot, 0.15),
                    (Joint::RightKnee, Joint::RightFoot, 0.15),
                ] {
                    let near = (0..=100)
                        .map(|k| off_segment(eye.lerp(met, k as f32 / 100.0), at(a), at(b)))
                        .fold(f32::INFINITY, f32::min);
                    assert!(
                        near > thick,
                        "{hand:?} {stroke:?}: {a:?} to {b:?} is {near:.2} from the line to the ball"
                    );
                }
            }
        }
    }

    #[test]
    fn each_stroke_moves_the_feet_as_a_batter_would() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let standing = batter(
                Look::OPENERS[0],
                &stance,
                &swing::bat(&stance, None, None, swing::Backlift::Timed, -2.0),
                &swing::STANCE,
            );
            let at = |f: &Figure, j: Joint| Vec3::from(figure::joint(f, j).unwrap().translation);
            // A right-hander's front foot is the left.
            let (front, back, back_knee) = if hand == Hand::Right {
                (Joint::LeftFoot, Joint::RightFoot, Joint::RightKnee)
            } else {
                (Joint::RightFoot, Joint::LeftFoot, Joint::LeftKnee)
            };
            for stroke in shot::Stroke::ALL {
                let spec = stroke.spec();
                let mid = spec.bat[1];
                let met = stance.place(Vec3::new(mid.x, mid.y, spec.contact_z));
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let (pose, body) = swing::play(
                    &stance,
                    Some((shot, stroke)),
                    Some((met, 0.6)),
                    swing::Backlift::Timed,
                    0.6,
                );
                let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                let moved = |j: Joint| stance.local(at(&f, j)) - stance.local(at(&standing, j));
                for foot in [front, back] {
                    let y = at(&f, foot).y - at(&standing, foot).y;
                    assert!(
                        y.abs() < 0.05,
                        "{hand:?} {stroke:?} {foot:?} off the ground by {y}"
                    );
                }
                let (fm, bm) = (moved(front), moved(back));
                match stroke {
                    shot::Stroke::SquareCut | shot::Stroke::Pull | shot::Stroke::Hook => assert!(
                        bm.z < -0.05 && bm.x < -0.12,
                        "{hand:?} {stroke:?} back and across: {bm}"
                    ),
                    _ => assert!(fm.z > 0.25, "{hand:?} {stroke:?} strides at the ball: {fm}"),
                }
                if stroke == shot::Stroke::Sweep {
                    let knee = at(&f, back_knee).y;
                    assert!(knee < 0.2, "{hand:?} the back knee is down: {knee}");
                }
            }
        }
    }

    #[test]
    fn off_the_bat_the_field_turns_to_the_ball() {
        art::installed();
        let sides = Sides::drawn(Default::default(), 0);
        for p in catches() {
            let hit = p.bat.expect("hit");
            let c = p.chase.expect("someone ran to it");
            let t = hit + 0.5;
            let ball = held(&p, t).unwrap_or_else(|| p.path.at(t));
            let figures = others(&p.delivery, Some(&p), sides, Look::OPENERS[1], t);
            for (k, f) in figures.iter().take(p.delivery.field.len()).enumerate() {
                if k == c.by || f.pose.speed > 0.5 {
                    continue;
                }
                let to = facing_to(f.feet, Vec3::new(ball.x, 0.0, ball.z));
                let off = (to - f.yaw + PI).rem_euclid(2.0 * PI) - PI;
                assert!(
                    off.abs() < 0.1,
                    "{} faces {off} off the ball",
                    p.delivery.field[k].name
                );
            }
        }
    }

    #[test]
    fn a_catcher_has_the_ball_in_both_hands() {
        art::installed();
        let caught = catches();
        assert!(caught.len() >= 3, "{} catches", caught.len());
        for p in &caught {
            let c = p.chase.expect("someone ran to it");
            for t in [c.arrive, c.arrive + 0.2, c.arrive + 1.2] {
                let sides = Sides::drawn(Default::default(), 0);
                let figures = others(&p.delivery, Some(p), sides, Look::OPENERS[1], t);
                let catcher = &figures[c.by];
                let ball = held(p, t).expect("in hand");
                for hand in [Joint::LeftHand, Joint::RightHand] {
                    let h: Vec3 = figure::joint(catcher, hand).unwrap().translation.into();
                    assert!(
                        h.distance(ball) < 0.16,
                        "{hand:?} at {t:.2} (arrive {:.2}, by {}): {h} vs the ball {ball}, taken {}",
                        c.arrive,
                        p.delivery.field[c.by].name,
                        p.path.at(c.arrive)
                    );
                }
            }
        }
    }

    /// Else a left-hander looks out from inside their own sleeve.
    #[test]
    fn both_hands_see_their_front_shoulder_in_the_same_place() {
        art::installed();
        for stroke in shot::Stroke::ALL {
            let spec = stroke.spec();
            let mid = spec.bat[1];
            let [right, left] = [Hand::Right, Hand::Left].map(|hand| {
                let stance = Stance::new(hand);
                let met = stance.place(Vec3::new(mid.x, mid.y, spec.contact_z));
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let (pose, body) = swing::play_within(
                    &stance,
                    Some((shot, stroke)),
                    Some((met, 0.6)),
                    swing::Backlift::Timed,
                    0.6,
                );
                let front = match hand {
                    Hand::Right => Joint::LeftShoulder,
                    Hand::Left => Joint::RightShoulder,
                };
                let f = batter_within(Look::OPENERS[0], &stance, &pose, &body);
                let at = Vec3::from(figure::joint(&f, front).unwrap().translation);
                hand.mirror(at - stance.eyes() - head_moved(&stance, &pose, &body))
            });
            let apart = left.distance(right);
            assert!(
                apart < 0.06,
                "{stroke:?}: {apart} apart, {left} and {right}"
            );
        }
    }

    #[test]
    fn the_body_turns_smoothly_to_keep_both_hands_on_the_bat() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for stroke in shot::Stroke::ALL {
                let spec = stroke.spec();
                let mid = spec.bat[1];
                let met = stance.place(Vec3::new(mid.x, mid.y, spec.contact_z));
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let mut last: Option<[Vec3; 2]> = None;
                let mut elbows: Option<[Vec3; 2]> = None;
                let mut bottom: Option<Vec3> = None;
                for i in 0..=220 {
                    let t = 0.1 + i as f32 * 0.01;
                    let (pose, body) = swing::play(
                        &stance,
                        Some((shot, stroke)),
                        Some((met, 0.6)),
                        swing::Backlift::Timed,
                        t,
                    );
                    let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                    let at = |j| -> Vec3 { figure::joint(&f, j).unwrap().translation.into() };
                    let (hips, chest) = (at(Joint::Hips), at(Joint::Chest));
                    let up = (chest - hips).normalize();
                    let [left, right] = glove_wrists(&grip(&f, &pose, hand));
                    for (elbow, wrist, held) in [
                        (Joint::LeftElbow, Joint::LeftHand, left),
                        (Joint::RightElbow, Joint::RightHand, right),
                    ] {
                        let out = (at(elbow) - hips).reject_from_normalized(up).length();
                        assert!(
                            out > 0.095,
                            "{hand:?} {stroke:?} {elbow:?} at {t:.2} is {out} from the spine"
                        );
                        let gap = at(wrist).distance(held);
                        assert!(
                            gap < 0.105,
                            "{hand:?} {stroke:?} {wrist:?} at {t:.2} is {gap} out of its glove"
                        );
                    }
                    let now = [at(Joint::LeftShoulder), at(Joint::RightShoulder)];
                    if let Some(was) = last {
                        let moved = now[0].distance(was[0]).max(now[1].distance(was[1]));

                        assert!(
                            moved < 0.105,
                            "{hand:?} {stroke:?} a shoulder jumps {moved} at {t:.2}"
                        );
                    }
                    last = Some(now);
                    let elbow = at(match hand {
                        Hand::Right => Joint::RightElbow,
                        Hand::Left => Joint::LeftElbow,
                    });
                    if let Some(was) = bottom {
                        let moved = elbow.distance(was);
                        assert!(
                            moved < 0.15,
                            "{hand:?} {stroke:?} the bottom elbow jumps {moved} at {t:.2}"
                        );
                    }
                    bottom = Some(elbow);
                    if t >= 0.6 {
                        let (pose, body) = swing::play_within(
                            &stance,
                            Some((shot, stroke)),
                            Some((met, 0.6)),
                            swing::Backlift::Timed,
                            t,
                        );
                        let first = batter_within(Look::OPENERS[0], &stance, &pose, &body);
                        let at = |j| Vec3::from(figure::joint(&first, j).unwrap().translation);
                        let [left, right] = glove_wrists(&grip(&first, &pose, hand));
                        assert!(at(Joint::LeftHand).distance(left) < 0.075);
                        assert!(at(Joint::RightHand).distance(right) < 0.075);
                        let now = [at(Joint::LeftElbow), at(Joint::RightElbow)];
                        if let Some(was) = elbows {
                            for (before, after) in was.into_iter().zip(now) {
                                assert!(
                                    before.distance(after) < 0.135,
                                    "{hand:?} {stroke:?} at {t}"
                                );
                            }
                        }
                        elbows = Some(now);
                    }
                }
            }
        }
    }

    #[test]
    fn the_bat_carries_on_from_the_bottom_arm_and_the_wrist_never_folds_back() {
        use game::shot::{Key, Shot, Stroke};

        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let (elbow, wrist) = match hand {
                Hand::Right => (Joint::RightElbow, Joint::RightHand),
                Hand::Left => (Joint::LeftElbow, Joint::LeftHand),
            };
            let bent = |(pose, body): (BatPose, Body)| {
                let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                let at = |j| Vec3::from(figure::joint(&f, j).unwrap().translation);
                (at(wrist) - at(elbow))
                    .angle_between(pose.along)
                    .to_degrees()
            };
            // Tapping the bat, too.
            for i in 0..=30 {
                let t = -2.5 + i as f32 * 0.05;
                let waits = bent(swing::play(&stance, None, None, swing::Backlift::Timed, t));
                assert!(waits < 60.0, "{hand:?} waits at {t:.2} bent {waits}");
            }
            for stroke in [
                Stroke::StraightDrive,
                Stroke::OffDrive,
                Stroke::CoverDrive,
                Stroke::SquareDrive,
                Stroke::OnDrive,
                Stroke::Flick,
            ] {
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let met = stance.place(swing::sweet(stroke));
                let at = |t: f32| {
                    bent(swing::play(
                        &stance,
                        Some((shot, stroke)),
                        Some((met, 0.6)),
                        swing::Backlift::Timed,
                        t,
                    ))
                };
                for i in 0..=60 {
                    let t = 0.1 + i as f32 * 0.01;
                    let bent = at(t);
                    assert!(bent < 115.0, "{hand:?} {stroke:?} at {t:.2}: bent {bent}");
                }
                let through = at(0.75);
                assert!(
                    through < 45.0,
                    "{hand:?} {stroke:?} goes through bent {through}"
                );
            }
        }
    }

    #[test]
    fn the_back_elbow_goes_out_to_the_side_as_the_bat_is_raised() {
        art::installed();
        for build in [Build::Man, Build::Woman] {
            for hand in [Hand::Right, Hand::Left] {
                let stance = Stance::new(hand);
                let arm = match hand {
                    Hand::Right => [Joint::RightShoulder, Joint::RightElbow, Joint::RightHand],
                    Hand::Left => [Joint::LeftShoulder, Joint::LeftElbow, Joint::LeftHand],
                };
                for lift in [0.9, 1.0] {
                    let held = swing::Backlift::Held(lift);
                    let (pose, body) = swing::play(&stance, None, None, held, 0.0);
                    let f = batter(Look { place: 0, build }, &stance, &pose, &body);
                    let [shoulder, elbow, wrist] =
                        arm.map(|j| hand.mirror(figure::joint(&f, j).unwrap().translation.into()));
                    let off =
                        (elbow - shoulder).reject_from_normalized((wrist - shoulder).normalize());
                    // A right-hander faces -x, the stumps behind at -z.
                    let (front, side) = (-off.x, -off.z);
                    assert!(
                        side > 0.08 && front < side * 0.5,
                        "{build:?} {hand:?} {lift}: {side} to the side, {front} in front"
                    );
                }
            }
        }
    }

    #[test]
    fn each_glove_grips_the_handle_on_its_own_arm() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let (pose, body) = swing::play(&stance, None, None, swing::Backlift::Timed, -2.0);
            let f = batter(Look::OPENERS[0], &stance, &pose, &body);
            let pair = grip(&f, &pose, hand);
            for (glove, wrist, elbow) in [
                (&pair[0], Joint::LeftHand, Joint::LeftElbow),
                (&pair[1], Joint::RightHand, Joint::RightElbow),
            ] {
                let at = |j| -> Vec3 { figure::joint(&f, j).unwrap().translation.into() };
                let off = glove.at.distance(at(wrist));
                assert!(off < 0.12, "{hand:?} {wrist:?} is {off} from its glove");
                assert!((glove.turn * Vec3::Y).dot(pose.along.normalize()) > 0.999);
                let bend = (glove.turn * TO_WRIST).angle_between(at(elbow) - at(wrist));
                assert!(bend.to_degrees() < 60.0, "{hand:?} {wrist:?}: {bend}");
            }
        }
    }

    #[test]
    fn both_hands_keep_their_vs_down_the_back_of_the_bat_toward_its_outside_edge() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for stroke in shot::Stroke::ALL {
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let met = stance.place(swing::sweet(stroke));
                for i in 0..=220 {
                    let t = i as f32 * 0.01;
                    let (pose, body) = swing::play(
                        &stance,
                        (t >= 0.1).then_some((shot, stroke)),
                        Some((met, 0.6)),
                        swing::Backlift::Timed,
                        t,
                    );
                    let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                    let pair = grip(&f, &pose, hand);
                    let face = pose.face.reject_from(pose.along).normalize();
                    let edge = pose.along.normalize().cross(face) * hand.side();
                    // A left hand's back is to its -X, a right hand's to its +X,
                    // and the V of either between that and its wrist.
                    for (glove, back) in pair.iter().zip([Vec3::NEG_X, Vec3::X]) {
                        let v = glove.turn * (back * 0.57 + Vec3::Z * 0.82);
                        let round = v.dot(edge).atan2(v.dot(-face)).to_degrees();
                        assert!(
                            (5.0..40.0).contains(&round),
                            "{hand:?} {stroke:?} at {t:.2}: a V is {round} from the spine"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn no_stroke_puts_an_arm_through_the_helmet() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for stroke in shot::Stroke::ALL {
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let met = stance.place(swing::sweet(stroke));
                for i in 10..=230 {
                    let t = i as f32 * 0.01;
                    let (pose, body) = swing::play(
                        &stance,
                        Some((shot, stroke)),
                        Some((met, 0.6)),
                        swing::Backlift::Timed,
                        t,
                    );
                    let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                    let at = |j| Vec3::from(figure::joint(&f, j).unwrap().translation);
                    let head = at(Joint::Head);
                    let middle = head + (head - at(Joint::Chest)).normalize() * 0.1;
                    for (elbow, wrist) in [
                        (Joint::LeftElbow, Joint::LeftHand),
                        (Joint::RightElbow, Joint::RightHand),
                    ] {
                        let near = off_segment(middle, at(elbow), at(wrist));
                        assert!(
                            near > 0.11,
                            "{hand:?} {stroke:?} at {t:.2}: {elbow:?} {near} off"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_top_arm_runs_on_into_its_hand_without_folding_the_wrist() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let (k, elbow, wrist) = match hand {
                Hand::Right => (0, Joint::LeftElbow, Joint::LeftHand),
                Hand::Left => (1, Joint::RightElbow, Joint::RightHand),
            };
            for stroke in [
                shot::Stroke::StraightDrive,
                shot::Stroke::CoverDrive,
                shot::Stroke::SquareCut,
                shot::Stroke::Pull,
            ] {
                let shot = Shot {
                    how: game::shot::Manner::FULL,
                    key: Key::Right,
                    soft: false,
                    pressed: 0.1,
                };
                let met = stance.place(swing::sweet(stroke));
                let bends = (10..=150).map(|i| {
                    let (pose, body) = swing::play(
                        &stance,
                        Some((shot, stroke)),
                        Some((met, 0.6)),
                        swing::Backlift::Timed,
                        i as f32 * 0.01,
                    );
                    let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                    let at = |j| Vec3::from(figure::joint(&f, j).unwrap().translation);
                    let hand = grip(&f, &pose, hand)[k].turn * TO_WRIST;
                    (at(elbow) - at(wrist)).angle_between(hand).to_degrees()
                });
                let (n, sum) = bends.fold((0.0, 0.0), |(n, sum), b| (n + 1.0, sum + b));
                let bent: f32 = sum / n;
                assert!(bent < 55.0, "{hand:?} {stroke:?}: bent {bent} on average");
            }
        }
    }

    #[test]
    fn both_batters_wear_helmets_in_their_sides_colours() {
        art::installed();
        let sides = Sides::drawn(crate::nation::Nation::SouthAfrica, 0);
        let stance = Stance::new(Hand::Right);
        let (pose, body) = swing::play(&stance, None, None, swing::Backlift::Timed, -2.0);
        let striker = dressed(
            batter(Look::OPENERS[0], &stance, &pose, &body),
            sides.batting.strip(),
        );
        let mut innings = Innings::new(Default::default(), Hand::Right, 0);
        let d = innings.bowl();
        let figures = others(&d, None, sides, Look::OPENERS[1], -1.0);
        for f in [&striker, figures.last().unwrap()] {
            assert_eq!(f.character, art::BATTER);
            assert_eq!(f.paint.hair, sides.batting.strip().trousers);
        }
    }

    /// Degrees each of `f`'s knees is bent from a straight leg, the left's
    /// then the right's.
    fn bends(f: &Figure) -> [f32; 2] {
        let at = |j: Joint| Vec3::from(figure::joint(f, j).unwrap().translation);
        let pelvis = figure::joint(f, Joint::Hips).unwrap();
        let across = Vec3::from(pelvis.matrix3.x_axis).normalize() * 0.09;
        [
            (Joint::LeftKnee, Joint::LeftFoot),
            (Joint::RightKnee, Joint::RightFoot),
        ]
        .map(|(knee, foot)| {
            let (knee, foot) = (at(knee), at(foot));
            // The hip on the knee's side.
            let hips = [at(Joint::Hips) + across, at(Joint::Hips) - across];
            let hip = if knee.distance(hips[0]) < knee.distance(hips[1]) {
                hips[0]
            } else {
                hips[1]
            };
            (knee - hip).angle_between(foot - knee).to_degrees()
        })
    }

    #[test]
    fn the_legs_are_never_bent_far_waiting_or_driving() {
        art::installed();
        let stance = Stance::new(Hand::Right);
        for t in [-2.0, -0.2, 0.2] {
            let (pose, body) = swing::play(&stance, None, None, swing::Backlift::Timed, t);
            for bent in bends(&batter(Look::OPENERS[0], &stance, &pose, &body)) {
                assert!((10.0..40.0).contains(&bent), "waiting at {t}: {bent}");
            }
        }
        use shot::Stroke::{CoverDrive, OffDrive, OnDrive, StraightDrive};
        for stroke in [StraightDrive, OffDrive, CoverDrive, OnDrive] {
            for y in [0.1, 0.25, 0.4, 0.6] {
                let at = 0.6;
                let shot = Shot {
                    how: shot::Manner::FULL,
                    key: Key::Any,
                    soft: false,
                    pressed: at - shot::lead(stroke),
                };
                let met = Some((stance.place(swing::sweet(stroke).with_y(y)), at));
                let play = |t| {
                    let timed = swing::Backlift::Timed;
                    let (pose, body) = swing::play(&stance, Some((shot, stroke)), met, timed, t);
                    (batter(Look::OPENERS[0], &stance, &pose, &body), pose)
                };
                let (f, pose) = play(at);
                let [front, back] = bends(&f);
                assert!(
                    front < 78.0 && back < 50.0,
                    "{stroke:?} at {y}: {front} {back}"
                );
                for (j, hold) in [Joint::LeftHand, Joint::RightHand]
                    .into_iter()
                    .zip(pose.held(Hand::Right))
                {
                    let gap = hold.distance(figure::joint(&f, j).unwrap().translation.into());
                    assert!(gap < 0.15, "{stroke:?} at {y}: {j:?} {gap} off the bat");
                }
                let [_, back] = bends(&play(at + 0.42).0);
                assert!(back < 25.0, "{stroke:?} finishes with it bent {back}");
            }
        }
    }

    #[test]
    fn the_batter_waits_with_the_bat_beside_them_and_the_knees_slightly_bent() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let (pose, body) = swing::play(&stance, None, None, swing::Backlift::Timed, -2.0);
            let f = batter(Look::OPENERS[0], &stance, &pose, &body);
            let at = |j: Joint| stance.local(figure::joint(&f, j).unwrap().translation.into());
            let bat = |u: f32| stance.local(pose.grip + pose.along.normalize() * u);
            for (knee, foot) in [
                (Joint::LeftKnee, Joint::LeftFoot),
                (Joint::RightKnee, Joint::RightFoot),
            ] {
                let bent = (at(knee) - at(foot)).angle_between(Vec3::Y).to_degrees();
                assert!((5.0..40.0).contains(&bent), "{hand:?} {knee:?} bent {bent}");
                for i in 0..=8 {
                    let near = off_segment(bat(0.3 + 0.07 * i as f32), at(knee), at(foot));
                    assert!(near > 0.14, "{hand:?} the bat is {near} from the {knee:?}");
                }
            }
            for (joint, held) in [Joint::LeftHand, Joint::RightHand]
                .into_iter()
                .zip(pose.held(hand))
            {
                let gap = at(joint).distance(stance.local(held));
                assert!(gap < 0.09, "{hand:?} {joint:?} is {gap} off the bat");
            }
        }
    }

    #[test]
    fn the_batter_stands_side_on_with_level_shoulders_and_hanging_arms() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for (t, straight) in [(-2.0, 0.85), (0.0, 0.7)] {
                let (pose, body) = swing::play(&stance, None, None, swing::Backlift::Timed, t);
                let f = batter(Look::OPENERS[0], &stance, &pose, &body);
                let at =
                    |j| -> Vec3 { hand.mirror(figure::joint(&f, j).unwrap().translation.into()) };
                let across = at(Joint::LeftShoulder) - at(Joint::RightShoulder);
                assert!(across.y.abs() < 0.05, "{hand:?} at {t}: level, {across}");
                let turned = (across.x / across.z).atan().to_degrees();
                assert!(turned.abs() < 12.0, "{hand:?} at {t}: {turned} off side-on");
                for [shoulder, elbow, wrist] in [
                    [Joint::LeftShoulder, Joint::LeftElbow, Joint::LeftHand],
                    [Joint::RightShoulder, Joint::RightElbow, Joint::RightHand],
                ]
                .map(|arm| arm.map(at))
                {
                    let long = shoulder.distance(elbow) + elbow.distance(wrist);
                    let reach = shoulder.distance(wrist) / long;
                    assert!(reach > straight, "{hand:?} at {t}: an arm bent to {reach}");
                }
            }
        }
    }

    #[test]
    fn a_step_at_the_crease_moves_one_foot_at_a_time_and_never_slides_one() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let ankles = |across: f32, forward: f32| {
                let mut stance = Stance::new(hand);
                stance.stand(across, forward);
                let (pose, body) = swing::play(&stance, None, None, swing::Backlift::Timed, -2.0);
                let f = batter(
                    Look::OPENERS[0],
                    &stance,
                    &pose,
                    &stepping(&stance, &body, 1.0),
                );
                [Joint::LeftFoot, Joint::RightFoot]
                    .map(|j| Vec3::from(figure::joint(&f, j).unwrap().translation))
            };
            for (x, z) in [(ACROSS_STEP, 0.0), (-ACROSS_STEP, 0.0), (0.0, FORWARD_STEP)] {
                let start = ankles(0.0, 0.0);
                let mut lifted = [0.0f32; 2];
                let mut was = start;
                for i in 1..=40 {
                    let u = i as f32 / 40.0;
                    let now = ankles(x * u, z * u);
                    let up = [0, 1].map(|k| now[k].y - start[k].y);
                    assert!(up[0].min(up[1]) < 0.01, "{hand:?} {x} {z}: both up at {u}");
                    for k in 0..2 {
                        lifted[k] = lifted[k].max(up[k]);
                        let slid = (now[k] - was[k]).with_y(0.0).length();
                        assert!(
                            up[k] > 0.002 || slid < 0.004,
                            "{hand:?} {x} {z}: slides {slid}"
                        );
                    }
                    was = now;
                }
                assert!(
                    lifted.iter().all(|&l| l > 0.04),
                    "{hand:?} {x} {z}: {lifted:?}"
                );
                for k in 0..2 {
                    let gone = was[k] - start[k];
                    assert!(
                        gone.distance(Vec3::new(x, 0.0, z)) < 0.01,
                        "{hand:?}: {gone}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_batter_holds_the_bat_in_both_hands() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let pose = BatPose {
                grip: stance.place(swing::GUARD_GRIP),
                along: stance.hand.mirror(swing::GUARD_ALONG),
                face: Vec3::Z,
            };
            let f = batter(Look::OPENERS[0], &stance, &pose, &swing::STANCE);
            let at = |j: Joint| Vec3::from(figure::joint(&f, j).unwrap().translation);
            let (l, r) = (at(Joint::LeftHand), at(Joint::RightHand));
            let s = at(Joint::LeftShoulder);
            let [lw, rw] = glove_wrists(&grip(&f, &pose, hand));
            assert!(
                l.distance(lw) < 0.03 && r.distance(rw) < 0.03,
                "{hand:?}: hands {l} {r}, gloves {lw} {rw}, shoulder {s}, feet {}",
                f.feet
            );
        }
    }
}
