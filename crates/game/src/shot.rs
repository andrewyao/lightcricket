//! The batter's strokes, and how one meets the ball.
//!
//! Keys to the screen's left, its right, straight back, or (on Easy) any
//! way at all. The key picks the side; the ball and the moment of the press pick the stroke. Of the
//! strokes that side offers whose bat line the ball comes near, the one
//! whose own moment the press is nearest is played: early, a drive in
//! front of square; late, a stroke square or behind it. Shift plays it
//! softly: more room, little power.
//!
//! A press sets when the bat comes down. Anywhere within the window the
//! level allows, and the room around the bat's middle, it meets the ball
//! as well as it can; only the time and distance past them cost it. Then
//! chance varies it. The press is the flick of the wrists, not the start
//! of the stride: it comes just before the ball does, and a late one meets
//! the ball deeper, nearer the stumps.

use glam::{Vec2, Vec3};

use crate::ball::{Ball, Flight};
use crate::difficulty::Tolerance;
use crate::ground;
use crate::rand::{Rng, normal};
use crate::stance::{Hand, Stance};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Toward the screen's left: a right-hander's leg side.
    Left,
    /// Toward its right: a right-hander's off side.
    Right,
    /// Back past the bowler: the drives either side of straight.
    Straight,
    /// Whichever way suits the ball: the one key Easy has.
    Any,
    /// The bat swung `left` degrees round to the screen's left from
    /// straight, a `long` way or a short one. A ball it middles in time
    /// goes there.
    Toward { left: i16, long: bool },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stroke {
    /// Driven back past the bowler.
    StraightDrive,
    /// Driven past mid-off.
    OffDrive,
    /// Driven through the covers.
    CoverDrive,
    /// Driven square on the off side, off the front foot.
    SquareDrive,
    /// A short, wide ball, slapped square off the back foot.
    SquareCut,
    /// Driven past mid-on.
    OnDrive,
    /// A ball on the pads, turned off them through midwicket.
    Flick,
    /// A slow ball swept round to leg, the back knee down.
    Sweep,
    /// A short ball, hit across the line to the leg side.
    Pull,
    /// A shorter one, at the head, helped round behind square.
    Hook,
}

impl Key {
    pub const ALL: [Key; 2] = [Key::Left, Key::Right];

    /// The ball guided `across`: from -1, square to the screen's left,
    /// through 0, back past the bowler, to 1, square to its right. Flat to
    /// leg it is swung hard; elsewhere it is kept along the ground.
    pub fn guided(across: f32, hand: Hand) -> Key {
        let left = (-across.clamp(-1.0, 1.0) * GUIDED_MOST).round() as i16;
        Key::Toward {
            left,
            long: f32::from(left).to_radians() * hand.side() > FLAT,
        }
    }

    /// Degrees round to the screen's left it was swung, if any way.
    pub fn left(self) -> Option<i16> {
        match self {
            Key::Toward { left, .. } => Some(left),
            _ => None,
        }
    }

    /// The stroke this swing is, with no ball to say: of its own, the one
    /// that goes nearest its way. A swing round to leg is a pull, not the
    /// sweep or the hook a ball's height would make it.
    pub fn plain(self, hand: Hand) -> Stroke {
        let off = |s: &Stroke| (s.spec().yaw - self.to_leg(hand)).abs();
        self.strokes(hand)
            .into_iter()
            .filter(|s| !matches!(s, Stroke::Sweep | Stroke::Hook))
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .unwrap_or(Stroke::StraightDrive)
    }

    /// The strokes a press might become, for a `hand`ed batter: for a
    /// side key, the straight drive and every stroke that goes this key's
    /// way on screen (a left-hander's left key is his off side); for the
    /// straight key, the drives near straight; for any, every stroke.
    pub fn strokes(self, hand: Hand) -> Vec<Stroke> {
        let yaw = |s: &Stroke| s.spec().yaw * hand.side();
        Stroke::ALL
            .into_iter()
            .filter(|s| match self {
                Key::Left => yaw(s) >= 0.0,
                Key::Right => yaw(s) <= 0.0,
                Key::Straight => yaw(s).abs() <= STRAIGHT,
                Key::Any => true,
                Key::Toward { .. } => self.swing(hand).is_some_and(|w| match w {
                    Swing::Pull => s.pulls() || s.on_drives(),
                    Swing::Nudge => s.pulls() && *s != Stroke::Hook || s.on_drives(),
                    Swing::Over | Swing::Drive(_) | Swing::Lofted(_) => {
                        !s.pulls() && (s.spec().yaw - self.to_leg(hand)).abs() <= NEAR
                    }
                }),
            })
            .collect()
    }

    /// How far round to leg a swing goes, in radians.
    fn to_leg(self, hand: Hand) -> f32 {
        match self {
            Key::Toward { left, .. } => f32::from(left).to_radians() * hand.side(),
            _ => 0.0,
        }
    }

    /// What a `hand`ed batter means by a swing, if this is one.
    fn swing(self, hand: Hand) -> Option<Swing> {
        let Key::Toward { long, .. } = self else {
            return None;
        };
        let to_leg = self.to_leg(hand);
        Some(match long {
            true if to_leg > FLAT => Swing::Pull,
            false if to_leg > FLAT => Swing::Nudge,
            true if to_leg < -SQUARE => Swing::Over,
            true => Swing::Lofted(to_leg),
            false => Swing::Drive(to_leg),
        })
    }

    /// Whether this is a short swing to leg, which only helps the ball on
    /// its way.
    pub fn nudges(self, hand: Hand) -> bool {
        self.swing(hand) == Some(Swing::Nudge)
    }

    /// Whether this is a long swing square on the off side, meant to go
    /// over the field.
    pub fn goes_over(self, hand: Hand) -> bool {
        self.swing(hand) == Some(Swing::Over)
    }

    /// Whether this swing is meant to lift the ball over the field: a cut
    /// over the top, or a long swing through the line.
    pub fn lofts(self, hand: Hand) -> bool {
        matches!(self.swing(hand), Some(Swing::Over | Swing::Lofted(_)))
    }

    /// Whether `stroke` is only for a ball that nothing this swing is meant
    /// for reaches.
    fn spares(self, stroke: Stroke, hand: Hand) -> bool {
        match self.swing(hand) {
            Some(Swing::Pull) => !matches!(stroke, Stroke::Pull | Stroke::Hook),
            Some(Swing::Nudge) => stroke != Stroke::Sweep && !stroke.on_drives(),
            Some(Swing::Over) => stroke != Stroke::SquareCut,
            Some(Swing::Drive(_) | Swing::Lofted(_)) | None => false,
        }
    }
}

/// What a batter means by swinging the bat some way.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Swing {
    /// Upright, or square on the off side along the ground: this many
    /// radians round to leg.
    Drive(f32),
    /// Long and flat to leg: a pull or a hook.
    Pull,
    /// Short and flat to leg: a sweep off spin, else a nudge.
    Nudge,
    /// Long and flat to the off side: a cut over the top.
    Over,
    /// Long, upright or through the off side: a drive over the top, this
    /// many radians round to leg.
    Lofted(f32),
}

/// Degrees off straight a ball is guided, at most.
const GUIDED_MOST: f32 = 80.0;
/// Radians off straight the straight key's strokes go, at most.
const STRAIGHT: f32 = 0.5;
/// Radians from the way of the swing its strokes go, at most.
const NEAR: f32 = 0.6;
/// Swung farther round to leg than this, in radians, the bat goes flat.
const FLAT: f32 = 0.6;
/// And farther round to the off side than this, it goes square.
const SQUARE: f32 = 0.95;
/// How much higher a cut over the top goes, in radians.
const OVER_LOFT: f32 = 0.4;

/// A stroke as a right-hander plays it, from an unmoved stance.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// Where down the pitch the bat meets the ball.
    pub contact_z: f32,
    /// The line the bat's middle sweeps across that plane, (x, y): the
    /// ball anywhere along it is middled.
    pub bat: [Vec2; 3],
    /// Where a middled ball goes: radians off straight back past the
    /// bowler, + toward the leg side.
    pub yaw: f32,
    /// And radians above level.
    pub loft: f32,
    /// The bat's speed through the ball, m/s.
    pub bat_speed: f32,
    /// Seconds from the press, the flick of the wrists, to the bat meeting
    /// the ball: a little longer for the full swing of a drive.
    pub lead: f32,
    /// How much more room than usual it gets.
    pub room: f32,
    /// The share of its power it finds off a yorker, a full ball, a good
    /// length and a short one: drive the full ball, pull the short one.
    pub lengths: [f32; 4],
}

/// Where each of `Spec::lengths` pitches, metres from the striker.
const PITCHED_AT: [f32; 4] = [1.0, 2.6, 5.0, 8.5];
/// One that would pitch nearer than this has not bounced when it meets the
/// bat: a full toss, as good to hit as a full ball.
const UNBOUNCED: f32 = 0.6;

impl Spec {
    /// The share of its power the stroke finds off a ball `pitched`
    /// metres from the striker.
    pub fn suits_length(&self, pitched: f32) -> f32 {
        if pitched < UNBOUNCED {
            return self.lengths[1];
        }
        let k = PITCHED_AT.iter().filter(|&&z| z <= pitched).count();
        match k {
            0 => self.lengths[0],
            4 => self.lengths[3],
            _ => {
                let t = (pitched - PITCHED_AT[k - 1]) / (PITCHED_AT[k] - PITCHED_AT[k - 1]);
                self.lengths[k - 1] + (self.lengths[k] - self.lengths[k - 1]) * t
            }
        }
    }
}

/// Balls slower than this, m/s from the hand, may be swept: spin, never
/// pace.
pub const SWEEPABLE: f32 = 100.0 / 3.6;

impl Stroke {
    /// In the order a tie between them goes: drives first.
    pub const ALL: [Stroke; 10] = [
        Stroke::StraightDrive,
        Stroke::OffDrive,
        Stroke::OnDrive,
        Stroke::Flick,
        Stroke::CoverDrive,
        Stroke::SquareDrive,
        Stroke::Sweep,
        Stroke::Pull,
        Stroke::SquareCut,
        Stroke::Hook,
    ];

    pub fn spec(self) -> Spec {
        // An upright bat at `x`, coming down at `z`.
        let drive = |x: f32, z: f32, yaw: f32, loft: f32, lead: f32| Spec {
            contact_z: z,
            bat: [Vec2::new(x, 0.05), Vec2::new(x, 0.45), Vec2::new(x, 0.85)],
            yaw,
            loft,
            bat_speed: 31.0,
            lead,
            room: 1.0,
            lengths: [0.55, 1.0, 0.78, 0.6],
        };
        match self {
            Stroke::StraightDrive => Spec {
                bat_speed: 32.0,
                ..drive(0.0, 2.0, 0.0, 0.12, 0.138)
            },
            Stroke::OffDrive => drive(-0.15, 1.95, -0.3, 0.12, 0.14),
            Stroke::CoverDrive => drive(-0.32, 1.85, -0.75, 0.12, 0.135),
            Stroke::OnDrive => drive(0.14, 1.9, 0.45, 0.12, 0.14),
            Stroke::Flick => Spec {
                bat_speed: 30.0,
                lengths: [0.65, 1.0, 0.92, 0.7],
                ..drive(0.33, 1.75, 0.95, 0.12, 0.13)
            },
            Stroke::SquareDrive => Spec {
                contact_z: 1.6,
                // Wide of off, the bat coming through at about 45 degrees.
                bat: [
                    Vec2::new(-0.8, 0.15),
                    Vec2::new(-0.5, 0.45),
                    Vec2::new(-0.24, 0.75),
                ],
                yaw: -1.3,
                loft: 0.084,
                bat_speed: 30.0,
                lead: 0.125,
                room: 1.3,
                lengths: [0.6, 1.0, 0.95, 0.75],
            },
            Stroke::SquareCut => Spec {
                contact_z: 1.2,
                // Wide of off and short: from waist height out to the
                // arms' full stretch.
                bat: [
                    Vec2::new(-1.2, 0.5),
                    Vec2::new(-0.8, 0.78),
                    Vec2::new(-0.21, 1.05),
                ],
                yaw: -1.65,
                loft: 0.06,
                bat_speed: 29.0,
                lead: 0.115,
                room: 1.5,
                lengths: [0.5, 0.65, 0.85, 1.0],
            },
            Stroke::Sweep => Spec {
                // In front of the front pad, as it strides down.
                contact_z: 1.85,
                // Low, from the stumps out past the pads to leg.
                bat: [
                    Vec2::new(-0.15, 0.1),
                    Vec2::new(0.3, 0.22),
                    Vec2::new(0.75, 0.42),
                ],
                yaw: 1.75,
                loft: 0.096,
                bat_speed: 25.0,
                lead: 0.125,
                room: 1.4,
                lengths: [0.6, 1.0, 0.9, 0.7],
            },
            Stroke::Pull => Spec {
                contact_z: 1.5,
                // Across the waist, and down and out to leg for one wide of
                // the pads.
                bat: [
                    Vec2::new(-0.5, 1.05),
                    Vec2::new(0.3, 0.95),
                    Vec2::new(0.85, 0.6),
                ],
                yaw: 1.5,
                loft: 0.19,
                bat_speed: 32.0,
                lead: 0.125,
                room: 1.5,
                lengths: [0.5, 0.6, 0.85, 1.0],
            },
            Stroke::Hook => Spec {
                contact_z: 1.3,
                // At the shoulder and the head, from outside off across to
                // leg.
                bat: [
                    Vec2::new(-0.55, 1.6),
                    Vec2::new(0.1, 1.5),
                    Vec2::new(0.7, 1.3),
                ],
                yaw: 2.2,
                loft: 0.4,
                bat_speed: 31.0,
                lead: 0.115,
                room: 1.5,
                lengths: [0.5, 0.55, 0.75, 1.0],
            },
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Stroke::StraightDrive => "Straight drive",
            Stroke::OffDrive => "Off drive",
            Stroke::CoverDrive => "Cover drive",
            Stroke::SquareDrive => "Square drive",
            Stroke::SquareCut => "Square cut",
            Stroke::OnDrive => "On drive",
            Stroke::Flick => "Flick",
            Stroke::Sweep => "Sweep",
            Stroke::Pull => "Pull",
            Stroke::Hook => "Hook",
        }
    }

    /// Whether `flight` is a ball this stroke may be played to at all.
    fn suits(self, flight: &Flight) -> bool {
        self != Stroke::Sweep || release_speed(flight) < SWEEPABLE
    }

    /// Whether the bat goes flat across the batter to the leg side.
    pub fn pulls(self) -> bool {
        matches!(self, Stroke::Sweep | Stroke::Pull | Stroke::Hook)
    }

    /// Whether it is driven to the leg side, the bat upright.
    fn on_drives(self) -> bool {
        matches!(self, Stroke::OnDrive | Stroke::Flick)
    }

    /// Whether it is played across the line, the bat flat.
    pub fn across(self) -> bool {
        matches!(
            self,
            Stroke::SquareCut | Stroke::Sweep | Stroke::Pull | Stroke::Hook
        )
    }
}

/// How fast `flight` left the hand, m/s.
fn release_speed(flight: &Flight) -> f32 {
    match flight.samples.as_slice() {
        [a, b, ..] => a.distance(*b) / crate::ball::DT,
        _ => 0.0,
    }
}

/// What the player pressed, and when: seconds after the ball was bowled.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Shot {
    pub key: Key,
    pub soft: bool,
    pub how: Manner,
    pub pressed: f32,
}

/// A soft stroke's bat speed and loft, as a share of the full stroke's.
const SOFT_POWER: f32 = 0.35;
const SOFT_LOFT: f32 = 0.2;
/// And how much more room it gets. It comes down as quickly, so the
/// same moment suits both.
const SOFT_ROOM: f32 = 1.5;
/// A soft stroke, played late under the eyes, misreads the ball less.
const SOFT_MISREAD: f32 = 0.6;

/// How a bat in the hand was swung, past which way and when. A key or a
/// click says none of it, and plays `FULL`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Manner {
    /// The bat's speed, as a share of the full stroke's. More is swung too
    /// hard: the ball goes no faster, with less control, so that nobody
    /// gains by flinging a phone about. A soft stroke has its own.
    pub power: f32,
    /// Radians the face was turned to leg of the swing: closed. To the off
    /// side, open, it is less than none.
    pub face: f32,
    /// How flat the swing was, from 0, upright, to 1, level.
    pub flat: Option<f32>,
}

/// The least power that a press on the line sends for six.
const FIRM: f32 = 0.9;
/// The farthest the face may be turned for it, radians.
const SQUARE_FACE: f32 = 0.12;
/// How fast control goes past full power: the power it goes with.
const WILD: i32 = 3;
/// And how much of it goes with each radian the face is turned.
const TURNED: f32 = 1.5;
/// And with a swing wholly wrong for the ball's height.
const WRONG_HEIGHT: f32 = 3.0;
/// The heights at the bat, in metres, that ask for an upright swing and
/// for a level one.
const UPRIGHT_AT: f32 = 0.1;
const LEVEL_AT: f32 = 1.1;
/// How far a swing may be from what the height asks, and where it is
/// wholly wrong.
const NEAR_ENOUGH: f32 = 0.5;
const WHOLLY_WRONG: f32 = 0.9;

impl Manner {
    pub const FULL: Manner = Manner {
        power: 1.0,
        face: 0.0,
        flat: None,
    };

    /// As much of it as counts: `share` of the way from `FULL`.
    pub fn counting(self, share: f32) -> Manner {
        Manner {
            power: 1.0 + (self.power - 1.0) * share,
            face: self.face * share,
            flat: self.flat.filter(|_| share > 0.0),
        }
    }

    /// How wrong the swing was for a ball met at `height`: 0 to 1.
    fn unfit(self, height: f32) -> f32 {
        let asks = ((height - UPRIGHT_AT) / (LEVEL_AT - UPRIGHT_AT)).clamp(0.0, 1.0);
        self.flat.map_or(0.0, |flat| {
            (((flat - asks).abs() - NEAR_ENOUGH) / (WHOLLY_WRONG - NEAR_ENOUGH)).clamp(0.0, 1.0)
        })
    }
}

impl Shot {
    /// How much more this shot misreads the ball, and is beaten, than a
    /// full one, `unfit` for the ball's height.
    fn wild(self, unfit: f32) -> f32 {
        let hurried = if self.soft {
            SOFT_MISREAD
        } else {
            self.how.power.max(1.0).powi(WILD)
        };
        hurried * (1.0 + TURNED * self.how.face.abs()) * (1.0 + WRONG_HEIGHT * unfit)
    }

    /// The bat's speed, as a share of the full stroke's.
    fn drive(self) -> f32 {
        if self.soft {
            SOFT_POWER
        } else {
            self.how.power.min(1.0)
        }
    }
}

impl Stroke {
    /// Whether it is played with a level bat.
    pub fn level(self) -> bool {
        self.pulls() || matches!(self, Stroke::SquareCut)
    }
}

/// Seconds from the press to the bat meeting the ball.
pub fn lead(stroke: Stroke) -> f32 {
    stroke.spec().lead
}

/// The quickest the bat comes down from ready to the ball.
pub const QUICKEST: f32 = 0.05;

/// How much nearer the stumps than its own place a late stroke may still
/// meet the ball, metres: beside the front pad, not behind the batter.
const DEEPER: f32 = 0.5;

/// When `flight` comes to the place `stroke` meets it from `stance`, and
/// the last moment a late bat may still meet it, deeper.
fn reachable(flight: &Flight, stance: &Stance, stroke: Stroke) -> Option<(f32, f32)> {
    let plane = stroke.spec().contact_z + stance.down();
    let cross = flight.crossing(plane, 0.0)?;
    let deepest = flight.crossing(plane - DEEPER, 0.0).unwrap_or(cross);
    Some((cross, deepest))
}

/// When `shot`'s bat would meet `flight`, if it does.
pub fn meets_at(flight: &Flight, stance: &Stance, shot: Shot, tolerance: Tolerance) -> Option<f32> {
    let stroke = choose(flight, stance, shot, tolerance);
    let (cross, deepest) = reachable(flight, stance, stroke)?;
    let down = shot.pressed + QUICKEST;
    (down <= deepest).then_some(down.max(cross))
}

/// How late a press `window` forgives for `stroke` to `flight`: never so
/// late that the bat could not come down before the ball is too deep.
pub fn late_window(flight: &Flight, stance: &Stance, stroke: Stroke, window: f32) -> f32 {
    let deeper = reachable(flight, stance, stroke).map_or(0.0, |(cross, deepest)| deepest - cross);
    window.min(lead(stroke) - QUICKEST + deeper)
}

/// How `stroke` would meet `flight` from `stance`: the press that brings
/// its bat down on the ball, and how far the ball passes from the line of
/// its middle. `None` if the ball never reaches it.
pub fn fit(flight: &Flight, stance: &Stance, stroke: Stroke) -> Option<(f32, f32)> {
    let spec = stroke.spec();
    let cross = flight.crossing(spec.contact_z + stance.down(), 0.0)?;
    let local = stance.local(flight.at(cross));
    // A cut needs width: a ball at the body can only be pulled, driven or
    // kept out.
    if stroke == Stroke::SquareCut && local.x > -CUT_WIDTH {
        return None;
    }
    let (miss, _) = off_the_middle(Vec2::new(local.x, local.y), spec.bat);
    Some((cross - spec.lead, miss))
}

/// How far to the off side of the stance the ball must pass, at the cut's
/// contact, to be cut: just outside off stump.
const CUT_WIDTH: f32 = 0.18;

/// Seconds of timing a metre off the bat's line counts as, when choosing
/// between strokes.
const LINE_SECONDS: f32 = 0.1;
/// Metres off the bat's line that a length wholly wrong for a stroke counts
/// as: a short ball is pulled or cut sooner than driven, though a straight
/// bat might come as near it.
const LENGTH_METRES: f32 = 0.9;

/// How badly `stroke` suits `flight`, `miss` from its line: in metres.
fn unsuited(flight: &Flight, stroke: Stroke, miss: f32) -> f32 {
    let pitched = flight.first_bounce(0.0).map_or(0.0, |(_, at)| at.z);
    miss + LENGTH_METRES * (1.0 - stroke.spec().suits_length(pitched))
}

/// The stroke `shot` plays to `flight`: of its key's strokes that suit
/// the ball and whose line it passes within their room, the one whose
/// moment the press is nearest, a metre off the line counting as
/// `LINE_SECONDS`. If the ball is near none, the one it passes nearest.
pub fn choose(flight: &Flight, stance: &Stance, shot: Shot, tolerance: Tolerance) -> Stroke {
    let room = |s: Stroke| s.spec().room * if shot.soft { SOFT_ROOM } else { 1.0 };
    let fits: Vec<(Stroke, f32, f32)> = shot
        .key
        .strokes(stance.hand)
        .into_iter()
        .filter(|s| s.suits(flight))
        .filter_map(|s| fit(flight, stance, s).map(|(at, miss)| (s, at, miss)))
        .collect();
    let near = fits
        .iter()
        .filter(|(s, _, miss)| *miss <= tolerance.reach * room(*s))
        .min_by(|a, b| {
            let cost = |&(s, at, miss): &(Stroke, f32, f32)| {
                (shot.pressed - at).abs() + unsuited(flight, s, miss) * LINE_SECONDS
            };
            let spare = |s: Stroke| shot.key.spares(s, stance.hand);
            spare(a.0)
                .cmp(&spare(b.0))
                .then(cost(a).total_cmp(&cost(b)))
        });
    near.or_else(|| fits.iter().min_by(|a, b| a.2.total_cmp(&b.2)))
        .map_or(Stroke::StraightDrive, |f| f.0)
}

/// The moment to press, in seconds after the ball was bowled, to meet it
/// on the middle, and the stroke that suits its line and length best, if
/// it reaches the bat at all. With `key`, only that key's strokes.
pub fn ideal_on(flight: &Flight, stance: &Stance, key: Option<Key>) -> Option<(f32, Stroke)> {
    let strokes = key.map_or(Stroke::ALL.to_vec(), |k| k.strokes(stance.hand));
    strokes
        .into_iter()
        .filter(|s| s.suits(flight))
        .filter_map(|s| fit(flight, stance, s).map(|(at, miss)| (unsuited(flight, s, miss), at, s)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at, s)| (at, s))
}

/// The same, whichever key.
pub fn ideal(flight: &Flight, stance: &Stance) -> Option<(f32, Stroke)> {
    ideal_on(flight, stance, None)
}

/// Half the bat's width, plus the ball's radius: the ball's centre this
/// near the line of the bat's middle meets the face.
const FACE: f32 = 0.09;
/// Past the room, this much farther off it catches an edge; farther, it
/// beats the bat.
const EDGE: f32 = 0.045;
const BEATEN: f32 = 0.09;
/// This far out of time, the bat is nowhere near it.
const TOO_EARLY_OR_LATE: f32 = 0.16;
/// And worse timing than this only edges it.
const EDGED_TIMING: f32 = 0.3;
/// How far each second early (late) turns a middled ball toward the leg
/// (off) side, and lifts (flattens) it.
const TIMING_TURN: f32 = 5.0;
const TIMING_LIFT: f32 = 2.5;
/// Inside the window the ball is middled all the same, but where it goes
/// still follows the moment: each second early (late) aims it this far to
/// leg (off), to a turn of `AIM_MOST` at most.
const AIM_TURN: f32 = 3.0;
const AIM_MOST: f32 = 0.45;
/// The spread of a middled ball's direction, in radians, however good the
/// batter: no two drives go to the same blade of grass.
const AIM_SPREAD: f32 = 0.14;
/// The share of the bat's power a press at the window's edge still finds.
const SOUR: f32 = 0.86;
/// A ball in the slot, the length the stroke wants, met on the moment, may
/// go over the top: by up to this many radians more.
const SLOT_LIFT: f32 = 0.5;
/// How readily: a draw within this many spreads of the mean, times how
/// much in the slot it is.
const GOES_OVER: f32 = 0.45;
/// Through the stroke early, inside the window, the bat comes up under the
/// ball: each second early lifts it this many radians, up to `EARLY_MOST`
/// seconds' worth.
const EARLY_LIFT: f32 = 0.7;
const EARLY_MOST: f32 = 0.2;
/// Bat on ball: a ball's speed off the bat is this share of its speed onto
/// it, plus `BAT_SHARE` of the bat's. A 0.16 kg ball, a bat that swings
/// like 0.45 kg, and restitution about 0.5.
const BALL_SHARE: f32 = 0.11;
const BAT_SHARE: f32 = 1.11;
/// An edge keeps this share of the ball's speed, glanced off its way by
/// about this many radians.
const EDGE_SPEED: f32 = 0.78;
const GLANCE_SPREAD: f32 = 0.14;
const EDGE_LIFT: f32 = 0.06;

/// How the bat met the ball.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Contact {
    /// Off the middle: 0 to 1, how cleanly.
    Middled { quality: f32 },
    /// A thick or thin edge, the outside one toward the slips.
    Edged { outside: bool },
}

/// When the bat met it, where, and how it left.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Hit {
    pub contact: Contact,
    pub at: f32,
    pub point: Vec3,
    pub vel: Vec3,
}

/// How the press measured up.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Timing {
    /// Seconds the press came after the moment that would have met the
    /// ball on the bat's middle: below 0, early.
    pub error: f32,
    /// How far the ball passed from the line of the bat's middle, metres.
    pub miss: f32,
    /// When the bat came down: the ball meets it then, if at all.
    pub swing: f32,
}

/// A stroke, played.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Stroked {
    pub stroke: Stroke,
    pub soft: bool,
    /// Pressed on the moment, on the right side: hit for six.
    pub perfect: bool,
    pub timing: Timing,
    pub hit: Option<Hit>,
}

/// The ball `flight` would have had, met by `shot` from `stance` with the
/// room `tolerance` gives.
pub fn play(
    flight: &Flight,
    stance: &Stance,
    shot: Shot,
    tolerance: Tolerance,
    rng: &mut Rng,
) -> Stroked {
    let shot = Shot {
        how: shot.how.counting(tolerance.manner),
        ..shot
    };
    // On the slider's line, on the right side: the ball's own stroke,
    // out of the ground.
    let on_the_line = ideal(flight, stance).filter(|&(at, best)| {
        !shot.soft
            && shot.how.power >= FIRM
            && shot.how.face.abs() <= SQUARE_FACE
            && shot.key.strokes(stance.hand).contains(&best)
            && !shot.key.spares(best, stance.hand)
            && (shot.pressed - at).abs() <= tolerance.perfect
    });
    let stroke =
        on_the_line.map_or_else(|| choose(flight, stance, shot, tolerance), |(_, best)| best);
    let sure = attempt(flight, stance, shot, stroke, tolerance, 0.0);
    let unfit = shot.how.unfit(sure.point.y) * tolerance.manner;
    if on_the_line.is_some()
        && unfit == 0.0
        && let Some((_, error, contact @ Contact::Middled { .. })) = sure.best
    {
        let meeting = Meeting {
            error,
            ..sure.meeting
        };
        return Stroked {
            stroke,
            soft: false,
            perfect: true,
            timing: sure.timing,
            hit: Some(Hit {
                contact,
                at: sure.at,
                point: sure.point,
                vel: meeting.six(sure.point, rng),
            }),
        };
    }
    // Pace leaves less time to see the ball move: slower balls, fewer
    // surprises.
    let pace = (release_speed(flight) / QUICK_RELEASE).clamp(0.5, 1.1);
    let misread = normal(rng) * tolerance.misread * pace * shot.wild(unfit);
    let a = attempt(flight, stance, shot, stroke, tolerance, misread);
    // Beaten: the ball did more than the batter saw, or the length was
    // wrong for the stroke. Less often played soft, under the eyes.
    let wrong = 1.0 - a.meeting.spec.suits_length(a.meeting.pitched);
    // Movement counts for more the less time there is to follow it.
    let late = moved(flight, a.at) * a.meeting.incoming.length() / QUICK;
    let beaten = tolerance.beaten
        * (BEATEN_BASE + BEATEN_MOVED * late + BEATEN_LENGTH * wrong)
        * shot.wild(unfit);
    let best = a.best.filter(|_| !rng.chance(beaten));
    Stroked {
        stroke,
        soft: shot.soft,
        perfect: false,
        timing: a.timing,
        hit: best.map(|(_, error, contact)| Hit {
            contact,
            at: a.at,
            point: a.point,
            vel: Meeting { error, ..a.meeting }.exit(contact, Some((rng, tolerance.sigma)))
                * if shot.soft { 1.0 } else { tolerance.power },
        }),
    }
}

/// The chance of being beaten, as a share of `Tolerance::beaten`: so
/// much anyway, so much more for each metre the ball moved off its line
/// late, and for a length wholly wrong for the stroke.
const BEATEN_BASE: f32 = 0.4;
const BEATEN_MOVED: f32 = 3.0;
const BEATEN_LENGTH: f32 = 2.0;
/// A quick ball's speed from the hand, m/s: late movement counts in full
/// at it.
const QUICK_RELEASE: f32 = 140.0 / 3.6;
/// A quick ball's speed onto the bat, m/s: movement counts in full at it.
const QUICK: f32 = 33.0;

/// How far across `flight` has moved by `at` from the line it was on
/// when it pitched, or from the hand if it has not: the swing and the
/// turn the batter had to follow late.
fn moved(flight: &Flight, at: f32) -> f32 {
    let from = flight.at(flight.start);
    let (pitched_at, pitched) = flight.first_bounce(0.0).unwrap_or((at, flight.at(at)));
    // The line from the hand to halfway, carried on to where it pitched
    // and to the bat.
    let half = flight.at(flight.start + (pitched_at - flight.start) * 0.5);
    let line = |z: f32| from.x + (half.x - from.x) * (z - from.z) / (half.z - from.z).min(-1e-3);
    let swing = (pitched.x - line(pitched.z)).abs();
    // Carried on along the way it came in, against where it went.
    let before = flight.vel(pitched_at - 0.02);
    let off = flight.at(at);
    let carried = pitched.x + before.x / before.z.min(-1e-3) * (off.z - pitched.z);
    let turn = (off.x - carried).abs();
    0.5 * swing + turn
}

/// One stroke tried against the ball.
struct Attempt {
    timing: Timing,
    at: f32,
    point: Vec3,
    meeting: Meeting,
    /// The best contact the window allows: its worth, timing and kind.
    best: Option<(f32, f32, Contact)>,
}

fn attempt(
    flight: &Flight,
    stance: &Stance,
    shot: Shot,
    stroke: Stroke,
    tolerance: Tolerance,
    misread: f32,
) -> Attempt {
    let aimed = match shot.key {
        Key::Toward { .. } => Some(shot.key.to_leg(stance.hand)),
        _ => None,
    };
    let spec = stroke.spec();
    let spec = Spec {
        yaw: aimed.unwrap_or(spec.yaw) + shot.how.face,
        loft: if shot.key.lofts(stance.hand) {
            spec.loft + OVER_LOFT
        } else {
            spec.loft * tolerance.loft
        },
        ..spec
    };
    let soft = shot.soft;
    let swing = shot.pressed + lead(stroke);
    let meeting = Meeting {
        spec,
        soft,
        power: shot.drive(),
        aimed: aimed.is_some(),
        hand: stance.hand,
        error: f32::INFINITY,
        early: 0.0,
        sweet: 1.0,
        pitched: 3.0,
        off: f32::INFINITY,
        outside: false,
        incoming: Vec3::NEG_Z,
    };
    let Some((cross, deepest)) = reachable(flight, stance, stroke) else {
        return Attempt {
            timing: Timing {
                error: f32::INFINITY,
                miss: f32::INFINITY,
                swing,
            },
            at: swing,
            point: Vec3::ZERO,
            meeting,
            best: None,
        };
    };
    // A bat that cannot be down by then meets the ball where it has got to.
    let meets = (shot.pressed + QUICKEST).clamp(cross, deepest);
    // Snap to a sample, so the ball's flight off the bat follows on.
    let i = ((meets - flight.start) / crate::ball::DT).floor() as usize;
    let at = flight.time(i);
    let point = flight.samples[i];
    let local = stance.local(point);
    let (miss, outside) = off_the_middle(Vec2::new(local.x, local.y), spec.bat);
    let timing = Timing {
        error: swing - cross,
        miss,
        swing,
    };
    let room = spec.room * if soft { SOFT_ROOM } else { 1.0 };
    let window = tolerance.window * room;
    // The bat goes where the batter read the ball, `misread` from where
    // it came: a ball they could reach can still find an edge, the outside
    // one if it left them.
    let short = (miss - tolerance.reach * room).max(0.0);
    let meeting = Meeting {
        off: short + misread.abs(),
        early: timing.error,
        sweet: (-(timing.error / tolerance.sweet).powi(2)).exp(),
        pitched: flight
            .first_bounce(0.0)
            .map_or(3.0, |(_, at)| at.z - stance.forward),
        outside: if short > 0.0 { outside } else { misread < 0.0 },
        incoming: flight.vel(at),
        ..meeting
    };
    // Anywhere in the window the bat finds the ball's best moment: only
    // the time past it counts.
    let error = if timing.error > 0.0 {
        (timing.error - late_window(flight, stance, stroke, window)).max(0.0)
    } else {
        (timing.error + window).min(0.0)
    };
    let meeting = Meeting { error, ..meeting };
    // The ball is past a bat that starts down too late for it.
    let past = shot.pressed + QUICKEST > deepest + crate::ball::DT;
    let best = meeting
        .contact()
        .filter(|_| !past)
        .map(|c| (carry(point, meeting.exit(c, None)), error, c));
    Attempt {
        timing,
        at,
        point,
        meeting,
        best,
    }
}

/// How far `p` lies from the segment `bat`, past the face, and whether it
/// passes on the bat's outside: the off side of an upright bat, over a
/// flat one.
fn off_the_middle(p: Vec2, bat: [Vec2; 3]) -> (f32, bool) {
    bat.windows(2)
        .map(|w| off_the_line(p, w[0], w[1]))
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .expect("a bat has a line")
}

/// The same for one straight piece of it, from `a` to `b`.
fn off_the_line(p: Vec2, a: Vec2, b: Vec2) -> (f32, bool) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    let near = a + ab * t;
    let d = p - near;
    let upright = ab.y.abs() > ab.x.abs();
    let outside = if upright { d.x < 0.0 } else { d.y > 0.0 };
    ((d.length() - FACE).max(0.0), outside)
}

/// One way the bat might meet the ball: `error` seconds out, `off` metres
/// past the room.
#[derive(Copy, Clone, Debug)]
struct Meeting {
    spec: Spec,
    soft: bool,
    /// The bat's speed, as a share of the full stroke's.
    power: f32,
    /// Whether the batter swung the way they meant it to go, so that
    /// inside the window the moment does not turn it.
    aimed: bool,
    hand: Hand,
    error: f32,
    off: f32,
    outside: bool,
    incoming: Vec3,
    /// Seconds the swing came after the ball's moment, window or not.
    early: f32,
    /// The share of the bat's power the press found: all of it on the
    /// moment, less toward the window's edges.
    sweet: f32,
    /// How far from the striker the ball pitched, which suits some strokes
    /// and not others.
    pitched: f32,
}

impl Meeting {
    fn contact(&self) -> Option<Contact> {
        let timely = 1.0 - (self.error / TOO_EARLY_OR_LATE).powi(2);
        if timely <= 0.0 || self.off > BEATEN {
            return None;
        }
        if self.off > EDGE || timely < EDGED_TIMING {
            return Some(Contact::Edged {
                outside: self.outside,
            });
        }
        let clean = 1.0 - 0.6 * self.off / EDGE;
        Some(Contact::Middled {
            quality: timely * clean,
        })
    }

    /// The ball's velocity off the bat. With `chance`, varied by it: its
    /// spread, as a share. Edges always take their chance.
    fn exit(&self, contact: Contact, chance: Option<(&mut Rng, f32)>) -> Vec3 {
        let v_in = self.incoming.length();
        let sigma = chance.as_ref().map_or(0.0, |c| c.1);
        let mut rng = chance.map(|c| c.0);
        // A draw of spread `sd`, or none without chance.
        let mut aim = |sd: f32| rng.as_mut().map_or(0.0, |r| normal(r) * sd);
        let (speed, yaw, loft) = match contact {
            Contact::Middled { quality } => {
                let suits = self.spec.suits_length(self.pitched);
                let power = self.power * (SOUR + (1.0 - SOUR) * self.sweet) * suits;
                // In the slot and on the moment: sometimes over the top.
                let slot = self.sweet * ((suits - 0.85) / 0.15).clamp(0.0, 1.0);
                let over = if aim(1.0).abs() < slot * GOES_OVER {
                    SLOT_LIFT * (0.85 + 0.15 * aim(1.0)).clamp(0.6, 1.2)
                } else {
                    0.0
                };
                let speed = (BALL_SHARE * v_in + BAT_SHARE * self.spec.bat_speed * power)
                    * (0.35 + 0.65 * quality);
                let loft = self.spec.loft * if self.soft { SOFT_LOFT } else { 1.0 };
                let turn = if self.aimed {
                    0.0
                } else {
                    (self.early * AIM_TURN).clamp(-AIM_MOST, AIM_MOST)
                };
                (
                    speed * (1.0 + aim(sigma)),
                    self.spec.yaw - turn - self.error * TIMING_TURN + aim(AIM_SPREAD),
                    loft + over + (-self.early).clamp(0.0, EARLY_MOST) * EARLY_LIFT
                        - self.error * TIMING_LIFT
                        + aim(sigma * 0.25),
                )
            }
            Contact::Edged { outside } => {
                // On along the ball's way, glanced aside: the outside edge
                // toward the slips, the inside toward fine leg.
                let glance = 0.12 + aim(GLANCE_SPREAD).abs();
                let way = if outside { glance } else { -glance * 1.5 };
                let rising = (self.incoming.y / v_in.max(1e-3)).asin();
                (
                    EDGE_SPEED * v_in,
                    std::f32::consts::PI + way,
                    rising + 0.04 + aim(EDGE_LIFT),
                )
            }
        };
        let dir = Vec3::new(yaw.sin() * loft.cos(), loft.sin(), yaw.cos() * loft.cos());
        self.hand.mirror(dir) * speed.max(0.5)
    }
}

/// The steepest a perfect hit leaves the bat, and the most it is helped
/// along, if the stroke's own way is a long one to the rope.
const SIX_LOFTS: [f32; 8] = [0.45, 0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8];
/// High enough over the rope that no one in the deep can reach it.
const SIX_CLEARS: f32 = 4.0;

impl Meeting {
    /// The velocity off the bat of a perfect hit from `from`: the stroke's
    /// way, give or take, at full power, as flat as still clears the rope
    /// well out of reach.
    fn six(&self, from: Vec3, rng: &mut Rng) -> Vec3 {
        let v_in = self.incoming.length();
        let yaw = self.spec.yaw + normal(rng) * AIM_SPREAD * 0.5;
        let full = BALL_SHARE * v_in + BAT_SHARE * self.spec.bat_speed;
        let along = |speed: f32, loft: f32| {
            let dir = Vec3::new(yaw.sin() * loft.cos(), loft.sin(), yaw.cos() * loft.cos());
            self.hand.mirror(dir) * speed
        };
        for boost in [1.0, 1.1, 1.2, 1.35, 1.5] {
            for loft in SIX_LOFTS {
                let vel = along(full * boost, loft);
                if clears(from, vel) {
                    return vel;
                }
            }
        }
        along(full * 1.5, 0.7)
    }
}

/// Whether a ball leaving `from` at `vel` is over the rope on the full,
/// out of a fielder's reach.
fn clears(from: Vec3, vel: Vec3) -> bool {
    let flight = Flight::fly(Ball::new(from, vel), 0.0, 8.0, |_, b| {
        ground::from_centre(b.pos) > ground::ROPE || (b.pos.y < 0.5 && b.vel.y < 0.0)
    });
    let end = *flight
        .samples
        .last()
        .expect("a flight has its first sample");
    flight.bounces.is_empty() && ground::from_centre(end) > ground::ROPE && end.y > SIX_CLEARS
}

/// How far a ball leaving `from` at `vel` gets: to where it stops, or past
/// the rope, counting a ball over it on the full farther still.
pub fn carry(from: Vec3, vel: Vec3) -> f32 {
    let ball = Ball {
        bounces: 1,
        ..Ball::new(from, vel)
    };
    let flight = Flight::fly(ball, 0.0, 15.0, |_, b| {
        ground::from_centre(b.pos) > ground::ROPE
    });
    let end = *flight
        .samples
        .last()
        .expect("a flight has its first sample");
    let gone = Vec2::new(end.x - from.x, end.z - from.z).length();
    if ground::from_centre(end) > ground::ROPE {
        gone + if flight.bounces.is_empty() {
            1000.0
        } else {
            500.0
        }
    } else {
        gone
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::delivery::{Bowler, Delivery, KEEPER_Z, Length, Line, aim, release};
    use crate::difficulty::Difficulty;

    /// A ball from a quick bowler at `kmh`, pitching at (x, z).
    #[test]
    fn only_a_wide_ball_is_cut() {
        let tolerance = Difficulty::Easy.tolerance();
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let off = Key::ALL
                .into_iter()
                .find(|k| k.strokes(hand).contains(&Stroke::SquareCut))
                .expect("a key cuts");
            let (mut in_line, mut near, mut wide) = (0, 0, 0);
            for i in 0..=30 {
                // Short, from wide of off to the pads.
                let d = ball_at((-1.0 + i as f32 * 0.05) * hand.side(), 8.0, 135.0);
                let at = d.flight.crossing(1.2, 0.0).expect("it comes");
                let passes = stance.local(d.flight.at(at)).x;
                let cut = (-40..=40).any(|ms| {
                    let shot = Shot {
                        how: Manner::FULL,
                        key: off,
                        soft: ms % 2 == 0,
                        pressed: 0.33 + ms as f32 * 0.005,
                    };
                    choose(&d.flight, &stance, shot, tolerance) == Stroke::SquareCut
                });
                // At the body or on the stumps: never cut.
                if passes > -0.15 {
                    assert!(!cut, "{hand:?} cut a ball passing at {passes}");
                    in_line += 1;
                }
                // Near off stump: cut without stepping away first.
                if (-0.28..-0.2).contains(&passes) && cut {
                    near += 1;
                }
                if passes < -0.6 && cut {
                    wide += 1;
                }
            }
            assert!(in_line > 5, "{hand:?}: {in_line} in line");
            assert!(near > 0, "{hand:?} cut nothing near off stump");
            assert!(wide > 3, "{hand:?} cut only {wide} wide short balls");
        }
    }

    pub(crate) fn ball_at(x: f32, z: f32, kmh: f32) -> Delivery {
        let ball = aim(
            release(Bowler::Pace, Default::default()),
            Vec2::new(x, z),
            kmh / 3.6,
            0.0,
            0.0,
        );
        Delivery {
            bowler: Bowler::Pace,
            style: crate::delivery::Style::of(Bowler::Pace),
            length: Length::Good,
            line: Line::Off,
            kmh,
            ball,
            flight: Flight::fly(ball, 0.0, 3.0, |_, b| b.pos.z < KEEPER_Z),
            field: crate::fielding::placings(Bowler::Pace, Hand::Right),
            grip: None,
            action: Default::default(),
            overstep: 0.0,
        }
    }

    /// The press that brings `key`'s bat down on `d` exactly, `late`
    /// seconds after it.
    pub(crate) fn press(d: &Delivery, stance: &Stance, key: Key, soft: bool, late: f32) -> Shot {
        pressing(d, stance, key, Stroke::StraightDrive, soft, late)
    }

    /// The press that brings `stroke`'s bat down on `d`, `late` seconds
    /// after it.
    pub(crate) fn pressing(
        d: &Delivery,
        stance: &Stance,
        key: Key,
        stroke: Stroke,
        soft: bool,
        late: f32,
    ) -> Shot {
        let cross = d
            .flight
            .crossing(stroke.spec().contact_z + stance.down(), 0.0)
            .unwrap();
        Shot {
            how: Manner::FULL,
            key,
            soft,
            pressed: cross - lead(stroke) + late,
        }
    }

    #[test]
    fn an_outside_edge_flies_behind_on_the_off_side_and_an_inside_one_to_leg() {
        for hand in [Hand::Right, Hand::Left] {
            for (outside, way) in [(true, -1.0), (false, 1.0)] {
                let m = Meeting {
                    spec: Stroke::CoverDrive.spec(),
                    aimed: false,
                    soft: false,
                    power: 1.0,
                    hand,
                    error: 0.0,
                    off: 0.06,
                    outside,
                    incoming: Vec3::new(0.0, 2.0, -30.0),
                    early: 0.0,
                    sweet: 1.0,
                    pitched: 3.0,
                };
                for seed in 0..10 {
                    let v = m.exit(
                        Contact::Edged { outside },
                        Some((&mut Rng::new(seed), 0.06)),
                    );
                    assert!(v.z < 0.0, "behind");
                    assert!(
                        v.x * hand.side() * way > 0.0,
                        "{hand:?} outside {outside}: {v}"
                    );
                }
            }
        }
    }

    fn exact() -> Tolerance {
        Tolerance {
            sigma: 0.0,
            misread: 0.0,
            ..Difficulty::Hard.tolerance()
        }
    }

    #[test]
    fn the_bat_never_meets_a_ball_that_has_gone_past() {
        use crate::innings::Innings;
        let stance = Stance::new(Hand::Right);
        for difficulty in Difficulty::ALL {
            let mut innings = Innings::new(Default::default(), Hand::Right, 7);
            let mut late_hits = 0;
            for ball in 0..60 {
                let d = innings.bowl();
                let Some((ideal, _)) = ideal(&d.flight, &stance) else {
                    continue;
                };
                for k in -6..=16 {
                    let shot = Shot {
                        how: Manner::FULL,
                        key: Key::Straight,
                        soft: false,
                        pressed: ideal + 0.02 * k as f32,
                    };
                    let mut rng = Rng::new(ball);
                    let tolerance = difficulty.tolerance();
                    let played = play(&d.flight, &stance, shot, tolerance, &mut rng);
                    if let Some(hit) = played.hit {
                        let after = hit.at - shot.pressed;
                        assert!(after > QUICKEST - 0.02, "{difficulty:?} {k}: {after}");
                        assert!(hit.point.z > 0.65, "{:?} at {}", played.stroke, hit.point);
                        late_hits += u32::from(k > 0);
                    }
                }
            }
            assert!(late_hits > 50, "a little late still finds it: {late_hits}");
        }
    }

    #[test]
    fn on_time_carries_farther_than_early_or_late() {
        let d = ball_at(-0.08, 3.0, 130.0);
        let stance = Stance::new(Hand::Right);
        let mut rng = Rng::new(1);
        let far = |late: f32, rng: &mut Rng| {
            let s = play(
                &d.flight,
                &stance,
                press(&d, &stance, Key::Right, false, late),
                exact(),
                rng,
            );
            let h = s.hit.expect("the bat finds it");
            carry(h.point, h.vel)
        };
        let on_time = far(0.0, &mut rng);
        let s = play(
            &d.flight,
            &stance,
            press(&d, &stance, Key::Right, false, 0.0),
            exact(),
            &mut rng,
        );
        assert_eq!(
            s.stroke,
            Stroke::StraightDrive,
            "a full ball on time is driven"
        );
        for late in [-0.25, -0.2, 0.08, 0.1] {
            assert!(on_time > far(late, &mut rng), "{late}s out went as far");
        }
        assert!(
            on_time > 500.0,
            "a middled straight drive reaches the rope: {on_time}"
        );
    }

    #[test]
    fn the_window_forgives_on_easy_what_it_punishes_on_hard() {
        let d = ball_at(-0.08, 3.0, 130.0);
        let stance = Stance::new(Hand::Right);
        let quality = |difficulty: Difficulty| {
            let tolerance = Tolerance {
                sigma: 0.0,
                misread: 0.0,
                ..difficulty.tolerance()
            };
            let shot = press(&d, &stance, Key::Right, false, -0.25);
            match play(&d.flight, &stance, shot, tolerance, &mut Rng::new(3)).hit {
                Some(Hit {
                    contact: Contact::Middled { quality },
                    ..
                }) => quality,
                _ => 0.0,
            }
        };
        assert!(
            quality(Difficulty::Easy) > 0.99,
            "within Easy's window it is perfect"
        );
        assert!(quality(Difficulty::Hard) < quality(Difficulty::Medium));
        assert!(quality(Difficulty::Medium) < 0.99);
    }

    #[test]
    fn early_goes_to_the_leg_side_and_late_to_the_off() {
        let d = ball_at(-0.08, 3.0, 130.0);
        let stance = Stance::new(Hand::Right);
        let x = |late: f32| {
            let s = play(
                &d.flight,
                &stance,
                press(&d, &stance, Key::Right, false, late),
                exact(),
                &mut Rng::new(1),
            );
            s.hit.unwrap().vel.x
        };
        // A right-hander's leg side is +X.
        assert!(x(-0.2) > 0.5 && x(0.1) < -0.2, "{} {}", x(-0.2), x(0.1));
    }

    #[test]
    fn keys_point_the_same_way_on_screen_for_either_hand() {
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            // A full ball a little either side of the stumps, on screen.
            for (x, key, way) in [(0.12, Key::Left, 1.0), (-0.3, Key::Right, -1.0)] {
                let d = ball_at(x, 2.5, 120.0);
                let (at, _) = ideal_on(&d.flight, &stance, Some(key)).expect("it reaches the bat");
                let shot = Shot {
                    how: Manner::FULL,
                    key,
                    soft: false,
                    pressed: at,
                };
                let s = play(&d.flight, &stance, shot, exact(), &mut Rng::new(1));
                let x = s.hit.expect("the bat finds it").vel.x;
                assert!(x * way > 1.0, "{hand:?} {key:?} went {x}");
            }
        }
    }

    #[test]
    fn the_way_and_the_length_of_the_swing_pick_the_stroke() {
        let mut rng = Rng::new(3);
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let mut swung = |to_leg: i16, long: bool, x: f32, z: f32, kmh: f32| {
                let left = to_leg * hand.side() as i16;
                let key = Key::Toward { left, long };
                let d = ball_at(x * hand.side(), z, kmh);
                let (pressed, _) = ideal_on(&d.flight, &stance, Some(key)).expect("a ball to hit");
                let shot = Shot {
                    how: Manner::FULL,
                    key,
                    soft: false,
                    pressed,
                };
                play(
                    &d.flight,
                    &stance,
                    shot,
                    Difficulty::Easy.tolerance(),
                    &mut rng,
                )
                .stroke
            };
            for to_leg in [45, 70, 90] {
                assert_eq!(swung(to_leg, true, 0.0, 10.0, 130.0), Stroke::Pull);
                assert_eq!(swung(to_leg, false, 0.2, 2.5, 85.0), Stroke::Sweep);
                assert_eq!(swung(to_leg, false, 0.1, 2.5, 130.0), Stroke::OnDrive);
            }
            for long in [true, false] {
                for to_leg in [-90, -45, 0] {
                    for (x, z) in [(0.0, 2.5), (-0.5, 4.0), (0.0, 10.0)] {
                        let s = swung(to_leg, long, x, z, 130.0);
                        assert!(!s.pulls(), "{to_leg} at {x} {z}: {s:?}");
                    }
                }
            }
            assert_eq!(swung(-90, false, -0.65, 4.0, 130.0), Stroke::SquareDrive);
            assert_eq!(swung(-90, true, -0.6, 8.0, 130.0), Stroke::SquareCut);
        }
    }

    #[test]
    fn a_long_cut_goes_over_the_field_and_a_short_one_along_the_ground() {
        let stance = Stance::new(Hand::Right);
        let d = ball_at(-0.6, 8.0, 130.0);
        let rises = |long: bool| {
            let key = Key::Toward { left: -90, long };
            let (at, _) = ideal_on(&d.flight, &stance, Some(key)).unwrap();
            let shot = Shot {
                how: Manner::FULL,
                key,
                soft: false,
                // A touch early: on the line, either is a six.
                pressed: at - 0.06,
            };
            let mut rng = Rng::new(3);
            let up: Vec<f32> = (0..200)
                .filter_map(|_| {
                    play(
                        &d.flight,
                        &stance,
                        shot,
                        Difficulty::Easy.tolerance(),
                        &mut rng,
                    )
                    .hit
                })
                .map(|h| h.vel.y.atan2(h.vel.x.hypot(h.vel.z)))
                .collect();
            up.iter().sum::<f32>() / up.len() as f32
        };
        let (long, short) = (rises(true), rises(false));
        assert!(long > short + 0.2, "{long} {short}");
    }

    #[test]
    fn a_long_drive_goes_over_the_top_and_a_short_one_along_the_ground() {
        let stance = Stance::new(Hand::Right);
        let d = ball_at(0.0, 2.5, 130.0);
        let rises = |long: bool| {
            let key = Key::Toward { left: 0, long };
            let (at, _) = ideal_on(&d.flight, &stance, Some(key)).unwrap();
            let shot = Shot {
                how: Manner::FULL,
                key,
                soft: false,
                // A touch late: on time, either is a six.
                pressed: at + 0.04,
            };
            let mut rng = Rng::new(3);
            let up: Vec<f32> = (0..200)
                .filter_map(|_| {
                    play(
                        &d.flight,
                        &stance,
                        shot,
                        Difficulty::Easy.tolerance(),
                        &mut rng,
                    )
                    .hit
                })
                .map(|h| h.vel.y.atan2(h.vel.x.hypot(h.vel.z)))
                .collect();
            up.iter().sum::<f32>() / up.len() as f32
        };
        let (long, short) = (rises(true), rises(false));
        assert!(long > short + 0.2, "{long} {short}");
    }

    #[test]
    fn a_guided_ball_is_swung_hard_only_flat_to_leg() {
        for hand in [Hand::Right, Hand::Left] {
            for i in -10..=10 {
                let across = i as f32 / 10.0 * hand.side();
                let key = Key::guided(across, hand);
                assert!(!key.lofts(hand), "{across} {hand:?}");
            }
        }
    }

    #[test]
    fn a_ball_met_in_time_goes_the_way_of_the_swing() {
        let mut rng = Rng::new(3);
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for left in (-105..=105).step_by(15) {
                let key = Key::Toward { left, long: true };
                assert!(!key.strokes(hand).is_empty(), "{left} {hand:?}");
                let (mut met, mut off) = (0, 0.0);
                for i in 0..400 {
                    let d = ball_at(-0.5 + (i % 100) as f32 * 0.01, 2.0 + (i % 9) as f32, 120.0);
                    let Some((at, _)) = ideal_on(&d.flight, &stance, Some(key)) else {
                        continue;
                    };
                    let shot = Shot {
                        how: Manner::FULL,
                        key,
                        soft: false,
                        pressed: at + normal(&mut rng) * 0.04,
                    };
                    let s = play(
                        &d.flight,
                        &stance,
                        shot,
                        Difficulty::Easy.tolerance(),
                        &mut rng,
                    );
                    if let Some(Hit {
                        contact: Contact::Middled { .. },
                        vel,
                        ..
                    }) = s.hit
                    {
                        met += 1;
                        off += (vel.x.atan2(vel.z).to_degrees() - f32::from(left)).abs();
                    }
                }
                assert!(met > 40, "{left} {hand:?}: {met} met");
                assert!(
                    off / met as f32 <= 12.0,
                    "{left} {hand:?}: {}",
                    off / met as f32
                );
            }
        }
    }

    #[test]
    fn a_guided_ball_goes_farther_round_the_farther_across_it_is_pressed() {
        let mut rng = Rng::new(3);
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let mut went = |across: f32| {
                let key = Key::guided(across, hand);
                let (mut met, mut right) = (0, 0.0);
                for i in 0..300 {
                    let x = -0.3 + (i % 50) as f32 * 0.01;
                    let d = ball_at(x * hand.side(), 2.0 + (i % 9) as f32, 120.0);
                    let Some((pressed, _)) = ideal_on(&d.flight, &stance, Some(key)) else {
                        continue;
                    };
                    let shot = Shot {
                        how: Manner::FULL,
                        key,
                        soft: false,
                        pressed,
                    };
                    let tolerance = Difficulty::Easy.tolerance();
                    let s = play(&d.flight, &stance, shot, tolerance, &mut rng);
                    if let Some(Hit {
                        contact: Contact::Middled { .. },
                        vel,
                        ..
                    }) = s.hit
                    {
                        met += 1;
                        right -= vel.x.atan2(vel.z).to_degrees();
                    }
                }
                assert!(met > 100, "{hand:?} {across}: {met} met");
                right / met as f32
            };
            let ways: Vec<f32> = (-5..=5).map(|k| went(k as f32 / 5.0)).collect();
            assert!(ways[5].abs() < 8.0, "the middle goes straight: {ways:?}");
            assert!(
                ways.windows(2)
                    .all(|w| (6.0..28.0).contains(&(w[1] - w[0]))),
                "{hand:?}: no jump, no dead spot: {ways:?}"
            );
        }
    }

    #[test]
    fn power_hits_the_ball_faster_but_too_much_only_costs_control() {
        let stance = Stance::new(Hand::Right);
        let d = ball_at(0.0, 2.5, 130.0);
        let tolerance = Difficulty::Hard.tolerance();
        // The middled ball's mean speed, and how many were not middled.
        let hit = |power: f32| {
            let shot = Shot {
                how: Manner {
                    power,
                    ..Manner::FULL
                },
                ..press(&d, &stance, Key::Right, false, 0.05)
            };
            let mut rng = Rng::new(3);
            let (mut sum, mut middled) = (0.0, 0);
            for _ in 0..4000 {
                let s = play(&d.flight, &stance, shot, tolerance, &mut rng);
                if let Some(h) = s.hit
                    && matches!(h.contact, Contact::Middled { .. })
                {
                    sum += h.vel.length();
                    middled += 1;
                }
            }
            (sum / middled as f32, 4000 - middled)
        };
        let (weak, full, wild) = (hit(0.7), hit(1.0), hit(1.15));
        assert!(weak.0 < full.0 * 0.85);
        assert!(wild.0 < full.0 * 1.01, "{wild:?} {full:?}");
        assert!(wild.1 > full.1, "{wild:?} {full:?}");
    }

    #[test]
    fn a_weak_swing_on_the_line_is_not_a_sure_six() {
        let stance = Stance::new(Hand::Right);
        let d = ball_at(0.0, 2.5, 130.0);
        let (pressed, stroke) = ideal(&d.flight, &stance).unwrap();
        let key = *Key::ALL
            .iter()
            .find(|k| k.strokes(Hand::Right).contains(&stroke))
            .unwrap();
        let weak = |power| Manner {
            power,
            ..Manner::FULL
        };
        for (level, how, perfect) in [
            (Difficulty::Hard, Manner::FULL, true),
            (Difficulty::Hard, weak(0.8), false),
            (Difficulty::Medium, weak(0.7), false),
            (Difficulty::Easy, weak(0.7), true),
        ] {
            let shot = Shot {
                key,
                soft: false,
                how,
                pressed,
            };
            let tolerance = level.tolerance();
            let s = play(&d.flight, &stance, shot, tolerance, &mut Rng::new(3));
            assert_eq!(s.perfect, perfect, "{level:?} {how:?}");
        }
    }

    /// Of 4000 drives to a ball in reach, a touch late, swung `how` at
    /// `level`: the mean degrees they went to leg, and how many were not
    /// middled.
    fn driven(level: Difficulty, how: Manner, hand: Hand) -> (f32, usize) {
        let stance = Stance::new(hand);
        let d = ball_at(0.0, 2.5, 130.0);
        let key = Key::Toward {
            left: 0,
            long: false,
        };
        let shot = Shot {
            how,
            ..pressing(&d, &stance, key, Stroke::StraightDrive, false, 0.04)
        };
        let mut rng = Rng::new(3);
        let ways: Vec<f32> = (0..4000)
            .filter_map(|_| play(&d.flight, &stance, shot, level.tolerance(), &mut rng).hit)
            .filter(|h| matches!(h.contact, Contact::Middled { .. }))
            .map(|h| (h.vel.x.atan2(h.vel.z) * hand.side()).to_degrees())
            .collect();
        let mean = ways.iter().sum::<f32>() / ways.len() as f32;
        (mean, 4000 - ways.len())
    }

    #[test]
    fn a_turned_face_sends_the_ball_its_way_by_level() {
        let turned = |degrees: f32| Manner {
            face: degrees.to_radians(),
            ..Manner::FULL
        };
        for hand in [Hand::Right, Hand::Left] {
            for (level, share) in [
                (Difficulty::Easy, 0.0),
                (Difficulty::Medium, 0.5),
                (Difficulty::Hard, 1.0),
            ] {
                let square = driven(level, Manner::FULL, hand).0;
                for degrees in [-20.0, 20.0] {
                    let went = driven(level, turned(degrees), hand).0 - square;
                    assert!(
                        (went - degrees * share).abs() < 3.0,
                        "{level:?} {hand:?} {degrees} {went}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_flat_swing_at_a_low_ball_misses_more_by_level() {
        let swung = |flat: f32| Manner {
            flat: Some(flat),
            ..Manner::FULL
        };
        let missed = |level, flat| driven(level, swung(flat), Hand::Right).1;
        assert_eq!(missed(Difficulty::Easy, 1.0), missed(Difficulty::Easy, 0.0));
        for level in [Difficulty::Medium, Difficulty::Hard] {
            assert!(missed(level, 1.0) > missed(level, 0.0), "{level:?}");
        }
    }

    #[test]
    fn the_ball_s_height_says_how_flat_to_swing() {
        let swung = |flat: f32| Manner {
            flat: Some(flat),
            ..Manner::FULL
        };
        let (upright, level) = (swung(0.0), swung(1.0));
        assert_eq!(upright.unfit(0.2), 0.0, "a drive at a full ball");
        assert_eq!(level.unfit(0.05), 1.0, "a pull at a yorker");
        assert_eq!(level.unfit(1.2), 0.0, "a pull at a bouncer");
        assert_eq!(upright.unfit(1.2), 1.0, "a drive at a bouncer");
        assert_eq!(Manner::FULL.unfit(1.2), 0.0, "a click says nothing");
    }

    #[test]
    fn a_swing_with_no_ball_is_the_stroke_that_goes_its_way() {
        for hand in [Hand::Right, Hand::Left] {
            for (to_leg, long, stroke) in [
                (0, false, Stroke::StraightDrive),
                (0, true, Stroke::StraightDrive),
                (25, false, Stroke::OnDrive),
                (-40, false, Stroke::CoverDrive),
                (-95, false, Stroke::SquareCut),
                (80, true, Stroke::Pull),
                (105, true, Stroke::Pull),
                (100, false, Stroke::Pull),
            ] {
                let left = to_leg * hand.side() as i16;
                let key = Key::Toward { left, long };
                assert_eq!(key.plain(hand), stroke, "{hand:?} {to_leg} {long}");
            }
        }
    }

    #[test]
    fn a_soft_stroke_has_more_room_and_less_power() {
        let d = ball_at(-0.08, 3.0, 130.0);
        let stance = Stance::new(Hand::Right);
        let speed = |soft: bool, late: f32| {
            let s = play(
                &d.flight,
                &stance,
                press(&d, &stance, Key::Right, soft, late),
                exact(),
                &mut Rng::new(1),
            );
            s.hit.map(|h| h.vel.length())
        };
        assert!(speed(true, 0.0).unwrap() < speed(false, 0.0).unwrap() * 0.6);
        assert!(speed(true, 0.024).unwrap() > 0.0);
    }

    #[test]
    fn a_key_never_plays_across_the_line_the_other_way() {
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for z in [3.0, 6.0, 8.0, 10.0, 11.5] {
                for x in [-0.7, -0.3, 0.0, 0.2] {
                    let d = ball_at(x * hand.side(), z, 130.0);
                    for late in [-0.1, 0.0, 0.05, 0.1, 0.15] {
                        for key in [Key::Left, Key::Right] {
                            let s = play(
                                &d.flight,
                                &stance,
                                press(&d, &stance, key, false, late),
                                exact(),
                                &mut Rng::new(1),
                            );
                            let way = s.stroke.spec().yaw * hand.side();
                            let wants = if key == Key::Left { 1.0 } else { -1.0 };
                            assert!(
                                s.stroke == Stroke::StraightDrive || way * wants > 0.0,
                                "{hand:?} {key:?} played a {:?}",
                                s.stroke
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_wide_one_is_cut_or_pulled() {
        let stance = Stance::new(Hand::Right);
        let tolerance = Tolerance {
            sigma: 0.0,
            misread: 0.0,
            ..Difficulty::Medium.tolerance()
        };
        // Pitching wide of off, then down the leg side, full and short.
        for (x, key, way) in [(-0.6, Key::Right, -1.0), (0.55, Key::Left, 1.0)] {
            for z in [4.0, 6.0, 8.0] {
                let d = ball_at(x, z, 130.0);
                let (at, _) = ideal(&d.flight, &stance).expect("it reaches the bat");
                let s = play(
                    &d.flight,
                    &stance,
                    Shot {
                        how: Manner::FULL,
                        key,
                        soft: false,
                        pressed: at,
                    },
                    tolerance,
                    &mut Rng::new(1),
                );
                let hit = s
                    .hit
                    .unwrap_or_else(|| panic!("{x} {z}: beaten, {:?}", s.timing));
                assert!(
                    matches!(
                        s.stroke,
                        Stroke::SquareCut | Stroke::SquareDrive | Stroke::Pull | Stroke::Flick
                    ),
                    "{x} {z}: {:?}",
                    s.stroke
                );
                assert!(
                    hit.vel.x * way > 3.0,
                    "{x} {z}: square that way, {}",
                    hit.vel
                );
            }
        }
    }

    #[test]
    fn a_bouncer_is_never_driven() {
        let d = ball_at(-0.08, 10.5, 140.0);
        let stance = Stance::new(Hand::Right);
        for late in [-0.05, 0.0, 0.05] {
            let s = play(
                &d.flight,
                &stance,
                press(&d, &stance, Key::Right, false, late),
                exact(),
                &mut Rng::new(1),
            );
            assert!(
                !matches!(s.hit.map(|h| h.contact), Some(Contact::Middled { .. })),
                "{late}: {:?}",
                s.stroke
            );
        }
    }

    #[test]
    fn pressing_on_the_hint_middles_it() {
        let stance = Stance::new(Hand::Right);
        for (x, z) in [(-0.08, 3.0), (-0.02, 10.0), (-0.6, 8.0)] {
            let d = ball_at(x, z, 130.0);
            let (at, stroke) = ideal(&d.flight, &stance).expect("it reaches the bat");
            let key = if stroke.spec().yaw > 0.0 {
                Key::Left
            } else {
                Key::Right
            };
            let s = play(
                &d.flight,
                &stance,
                Shot {
                    how: Manner::FULL,
                    key,
                    soft: false,
                    pressed: at,
                },
                exact(),
                &mut Rng::new(1),
            );
            assert!(
                matches!(s.hit, Some(Hit { contact: Contact::Middled { quality }, .. }) if quality > 0.75),
                "{x} {z}: {:?} {:?}",
                s.stroke,
                s.hit
            );
        }
    }

    #[test]
    fn there_is_time_to_see_the_ball_before_the_moment_to_press() {
        // A person takes about a quarter of a second to react.
        const SEEN: f32 = 0.3;
        let mut rng = Rng::new(11);
        let stance = Stance::new(Hand::Right);
        for difficulty in Difficulty::ALL {
            for style in &crate::delivery::ATTACK {
                for _ in 0..200 {
                    let d = Delivery::bowled_by(
                        &mut rng,
                        difficulty.bowling(false),
                        style,
                        false,
                        stance.hand,
                    );
                    let Some((at, stroke)) = ideal(&d.flight, &stance) else {
                        continue;
                    };
                    assert!(
                        at >= SEEN,
                        "{difficulty:?} {}: {stroke:?} off {:.0} km/h wants a press at {at:.3}s",
                        style.name,
                        d.kmh
                    );
                }
            }
        }
    }

    /// For each stroke, a ball that suits it, (x, z, km/h), and the key
    /// a right-hander plays it with.
    const SUITED: [(Stroke, f32, f32, f32, Key); 10] = [
        (Stroke::StraightDrive, -0.05, 2.5, 130.0, Key::Right),
        (Stroke::OffDrive, -0.17, 2.5, 130.0, Key::Right),
        (Stroke::CoverDrive, -0.35, 2.5, 130.0, Key::Right),
        (Stroke::SquareDrive, -0.65, 4.0, 130.0, Key::Right),
        (Stroke::SquareCut, -0.55, 8.0, 130.0, Key::Right),
        (Stroke::OnDrive, 0.13, 2.5, 130.0, Key::Left),
        (Stroke::Flick, 0.33, 3.5, 130.0, Key::Left),
        (Stroke::Sweep, 0.2, 2.5, 85.0, Key::Left),
        (Stroke::Pull, 0.0, 10.0, 130.0, Key::Left),
        (Stroke::Hook, 0.0, 11.5, 140.0, Key::Left),
    ];

    fn mirrored(key: Key, hand: Hand) -> Key {
        match (key, hand) {
            (Key::Left, Hand::Left) => Key::Right,
            (Key::Right, Hand::Left) => Key::Left,
            (k, _) => k,
        }
    }

    #[test]
    fn each_stroke_is_played_to_the_ball_that_suits_it() {
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            for (stroke, x, z, kmh, key) in SUITED {
                let d = ball_at(x * hand.side(), z, kmh);
                let key = mirrored(key, hand);
                let (at, _) = fit(&d.flight, &stance, stroke).expect("it reaches the bat");
                let shot = Shot {
                    how: Manner::FULL,
                    key,
                    soft: false,
                    pressed: at,
                };
                let s = play(&d.flight, &stance, shot, exact(), &mut Rng::new(1));
                assert_eq!(s.stroke, stroke, "{hand:?} {key:?}");
                let hit = s
                    .hit
                    .unwrap_or_else(|| panic!("{hand:?} {stroke:?} beaten"));
                assert!(
                    matches!(hit.contact, Contact::Middled { quality } if quality > 0.9),
                    "{hand:?} {stroke:?} middled: {:?}",
                    hit.contact
                );
                // Where it goes, as a right-hander's yaw: + to leg.
                let yaw = (hit.vel.x * hand.side()).atan2(hit.vel.z);
                let want = stroke.spec().yaw;
                assert!(
                    (yaw - want).abs() < 0.45,
                    "{hand:?} {stroke:?} went {yaw}, not near {want}"
                );
            }
        }
    }

    #[test]
    fn an_early_press_drives_and_a_late_one_goes_square() {
        let stance = Stance::new(Hand::Right);
        let tolerance = Tolerance {
            sigma: 0.0,
            misread: 0.0,
            ..Difficulty::Medium.tolerance()
        };
        let stroke = |d: &Delivery, key: Key, toward: Stroke, late: f32| {
            let (at, _) = fit(&d.flight, &stance, toward).unwrap();
            let shot = Shot {
                how: Manner::FULL,
                key,
                soft: false,
                pressed: at + late,
            };
            play(&d.flight, &stance, shot, tolerance, &mut Rng::new(1)).stroke
        };
        // A slow ball full on leg stump: driven early, swept late.
        let slow = ball_at(0.15, 2.5, 85.0);
        assert_eq!(
            stroke(&slow, Key::Left, Stroke::OnDrive, -0.05),
            Stroke::OnDrive
        );
        assert_eq!(stroke(&slow, Key::Left, Stroke::Sweep, 0.05), Stroke::Sweep);
        // A quick short ball on the stumps: driven early, pulled late.
        let short = ball_at(0.0, 8.0, 135.0);
        assert_eq!(
            stroke(&short, Key::Left, Stroke::OnDrive, -0.05),
            Stroke::OnDrive
        );
        assert_eq!(stroke(&short, Key::Left, Stroke::Pull, 0.03), Stroke::Pull);
        // A good length, wide of off: driven square early, cut late.
        let wide = ball_at(-0.7, 6.0, 130.0);
        assert_eq!(
            stroke(&wide, Key::Right, Stroke::SquareDrive, -0.03),
            Stroke::SquareDrive
        );
        assert_eq!(
            stroke(&wide, Key::Right, Stroke::SquareCut, 0.03),
            Stroke::SquareCut
        );
    }
}
