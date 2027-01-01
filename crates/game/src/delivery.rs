//! What the bowler sends down: its pace, where it pitches, and how it
//! moves, and the release that puts it there.

use crate::fielding::{Fielder, placings};
use glam::{Vec2, Vec3};

use crate::ball::{Ball, Flight};
use crate::difficulty::{Bowling, Difficulty};
use crate::rand::{Rng, normal, pick};
use crate::stance::Hand;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Bowler {
    Pace,
    Spin,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Length {
    /// It reaches the batter without bouncing.
    FullToss,
    Yorker,
    Full,
    Good,
    Short,
    Bouncer,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    WideOff,
    Off,
    Middle,
    Leg,
}

impl Length {
    pub fn name(self) -> &'static str {
        match self {
            Length::FullToss => "Full toss",
            Length::Yorker => "Yorker",
            Length::Full => "Full",
            Length::Good => "Good length",
            Length::Short => "Short",
            Length::Bouncer => "Bouncer",
        }
    }

    /// How far from the striker's stumps it pitches.
    fn range(self, bowler: Bowler) -> (f32, f32) {
        match (bowler, self) {
            (_, Length::FullToss) => (-4.0, 0.0),
            (_, Length::Yorker) => (0.7, 1.5),
            (Bowler::Pace, Length::Full) => (2.0, 3.5),
            (Bowler::Pace, Length::Good) => (4.0, 6.5),
            (Bowler::Pace, Length::Short) => (7.0, 9.0),
            (Bowler::Pace, Length::Bouncer) => (9.5, 11.5),
            (Bowler::Spin, Length::Full) => (1.8, 3.0),
            (Bowler::Spin, Length::Good) => (3.0, 5.0),
            (Bowler::Spin, Length::Short | Length::Bouncer) => (5.5, 7.0),
        }
    }

    /// What a ball pitching `z` from the striker's stumps is: the length
    /// whose range is nearest.
    pub fn of(bowler: Bowler, z: f32) -> Length {
        let off = |l: Length| {
            let (from, to) = l.range(bowler);
            (from - z).max(z - to).max(0.0)
        };
        // A spinner's bouncer is only short.
        [Length::FullToss]
            .into_iter()
            .chain(LENGTHS)
            .min_by(|&a, &b| off(a).total_cmp(&off(b)))
            .unwrap_or(Length::Good)
    }
}

impl Line {
    /// Where across it pitches, a right-hander's x.
    fn range(self) -> (f32, f32) {
        match self {
            Line::WideOff => (-0.6, -0.4),
            Line::Off => (-0.25, -0.1),
            Line::Middle => (-0.05, 0.05),
            Line::Leg => (0.08, 0.2),
        }
    }

    /// The line a ball pitching at a right-hander's `x` is on.
    fn of(x: f32) -> Line {
        let off = |l: Line| {
            let (from, to) = l.range();
            (from - x).max(x - to).max(0.0)
        };
        LINES
            .into_iter()
            .min_by(|&a, &b| off(a).total_cmp(&off(b)))
            .unwrap_or(Line::Middle)
    }
}

/// One ball, bowled.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivery {
    pub bowler: Bowler,
    /// Who bowled it.
    pub style: &'static Style,
    pub length: Length,
    pub line: Line,
    pub kmh: f32,
    /// As it leaves the hand, at time 0.
    pub ball: Ball,
    /// Its flight if nothing stops it, until it passes the keeper.
    pub flight: Flight,
    /// The field set for it, in the world.
    pub field: [Fielder; 11],
    /// How it was held, if a player bowled it.
    pub grip: Option<&'static Grip>,
    pub action: Action,
    /// How far over the popping crease the bowler's front foot came down, in
    /// metres: 0 for a fair ball, more for a no-ball.
    pub overstep: f32,
}

/// A way to hold the ball, for a player bowling: what it does that the
/// bowler's stock ball does not.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Grip {
    pub name: &'static str,
    /// Its pace, as a share of the bowler's own.
    pub pace: f32,
    /// How it moves in the air, in m/s²: - away from the batter.
    pub swing: f32,
    /// How it turns off the pitch from a right arm, in m/s: - to a
    /// right-hander's off side, whichever way the batter stands. From a left
    /// arm it turns the other way.
    pub turn: f32,
    /// How much more it may move off the pitch, either way.
    pub seam: f32,
    /// How high it bounces, least to most, against the usual.
    pub kick: (f32, f32),
}

/// A ball as a player lets go of it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Release {
    /// Where on the pitch it is meant to land, (x, z).
    pub spot: Vec2,
    pub grip: &'static Grip,
    pub action: Action,
    /// Seconds after the right moment it was let go, - before it. `None` if
    /// the bowler ran on and never did.
    pub late: Option<f32>,
}

/// The latest a ball can be let go, in seconds after the right moment.
pub const LATEST: f32 = 0.18;

/// Metres a ball let go one window late falls short of its spot; as early, it
/// goes as much further.
const SHORT_BY: f32 = 1.1;
/// The most it goes further, or falls short.
const MOST_FURTHER: f32 = 6.0;
const MOST_SHORT: f32 = 4.0;
/// How far a ball strays from where it was sent, across and along, as a
/// standard deviation: at the right moment, and more for each window off it.
const STRAY: Vec2 = Vec2::new(0.05, 0.2);
const STRAY_MORE: Vec2 = Vec2::new(0.07, 0.2);
/// The most windows off that count toward that.
const STRAY_MOST: f32 = 3.0;
/// The full toss that goes furthest would land this far behind the stumps.
const FURTHEST: f32 = -2.5;
/// The shortest ball a bowler pitches. A spinner's any shorter would only sit
/// up and turn past everything.
fn shortest(bowler: Bowler) -> f32 {
    match bowler {
        Bowler::Pace => 13.0,
        Bowler::Spin => 8.0,
    }
}

/// Where a `bowler` may aim: the most either side of the middle stump, and the
/// fullest and the shortest.
pub fn aims(bowler: Bowler) -> (f32, [f32; 2]) {
    match bowler {
        Bowler::Pace => (0.8, [0.6, 11.0]),
        Bowler::Spin => (0.8, [0.6, 7.0]),
    }
}

/// How often the bowler oversteps, at the right moment and at the latest.
const OVERSTEPS: (f32, f32) = (0.02, 0.3);

impl Release {
    /// The chance of overstepping.
    pub fn no_ball(&self) -> f32 {
        let (least, most) = OVERSTEPS;
        self.late.map_or(1.0, |late| {
            least + (most - least) * (late / LATEST).clamp(0.0, 1.0)
        })
    }

    /// Where it lands, for a bowler whose level forgives `window` seconds.
    fn lands(&self, rng: &mut Rng, bowler: Bowler, window: f32) -> Vec2 {
        let miss = self.late.unwrap_or(LATEST).min(LATEST) / window;
        let short = (miss * SHORT_BY).clamp(-MOST_FURTHER, MOST_SHORT);
        let stray = STRAY + STRAY_MORE * miss.abs().min(STRAY_MOST);
        let off = Vec2::new(normal(rng), normal(rng)) * stray;
        let at = self.spot + Vec2::Y * short + off;
        Vec2::new(at.x, at.y.clamp(FURTHEST, shortest(bowler)))
    }
}

/// The hand a bowler bowls with, and the side of the stumps they run past.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Action {
    pub arm: Hand,
    /// Around the wicket: the bowling arm is the one away from the stumps.
    pub around: bool,
}

/// How far from the middle of the pitch a bowler runs in.
pub const RUNS_IN: f32 = 0.57;

impl Action {
    /// The side of the stumps they run past: -1 for a right-arm bowler over
    /// the wicket, whose x is negative, or 1.
    pub fn lane(self) -> f32 {
        if self.around {
            self.arm.side()
        } else {
            -self.arm.side()
        }
    }
}

/// Where the bowler lets go.
pub fn release(bowler: Bowler, action: Action) -> Vec3 {
    // How far the hand is from the body's own line.
    let (reach, y, z) = match bowler {
        Bowler::Pace => (0.32, 2.2, 18.8),
        Bowler::Spin => (0.27, 1.95, 19.1),
    };
    let x = action.lane() * RUNS_IN + action.arm.side() * reach;
    Vec3::new(x, y, z)
}

/// Behind the stumps, where the keeper takes it.
pub const KEEPER_Z: f32 = -12.0;

/// One bowler in the attack: their action, their pace, what they do with
/// the ball, and where they like to pitch it. Paces are at full strength;
/// easier games bowl slower and looser.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Style {
    pub name: &'static str,
    pub kind: Bowler,
    /// km/h, their stock ball, slowest to quickest.
    pub kmh: (f32, f32),
    /// How far they swing it in the air, and the share that swings away
    /// from a right-hander.
    pub swing: f32,
    pub away: f32,
    /// How much it moves off the seam, either way.
    pub seam: f32,
    /// How far it turns, and the share that turns away from a
    /// right-hander: the leg-break, or the off-spinner's arm ball.
    pub turn: f32,
    pub turn_away: f32,
    /// How often they pitch it a yorker, full, good, short, bouncer.
    pub lengths: [f32; 5],
    /// And wide of off, off, middle, leg.
    pub lines: [f32; 4],
    /// The share of slower balls.
    pub slower: f32,
    /// The ways a player bowling as them may hold the ball, the stock one
    /// first.
    pub grips: &'static [Grip],
}

/// The attack, five bowlers of two overs each.
pub const ATTACK: [Style; 5] = [
    Style {
        name: "Opening quick",
        kind: Bowler::Pace,
        kmh: (133.0, 145.0),
        swing: 1.0,
        away: 0.8,
        seam: 0.3,
        turn: 0.0,
        turn_away: 0.0,
        lengths: [0.1, 0.2, 0.4, 0.2, 0.1],
        lines: [0.18, 0.42, 0.28, 0.12],
        slower: 0.05,
        grips: &[
            Grip {
                name: "Fast",
                pace: 1.0,
                swing: -0.6,
                turn: 0.0,
                seam: 0.15,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Cross-seam",
                pace: 0.97,
                swing: 0.0,
                turn: 0.0,
                seam: 0.1,
                kick: (0.75, 1.3),
            },
            Grip {
                name: "Slower",
                pace: 0.78,
                swing: 0.0,
                turn: 0.0,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
        ],
    },
    Style {
        name: "Swing bowler",
        kind: Bowler::Pace,
        kmh: (122.0, 134.0),
        swing: 1.8,
        away: 0.55,
        seam: 0.15,
        turn: 0.0,
        turn_away: 0.0,
        lengths: [0.12, 0.35, 0.34, 0.16, 0.03],
        lines: [0.14, 0.41, 0.29, 0.16],
        slower: 0.1,
        grips: &[
            Grip {
                name: "Outswing",
                pace: 1.0,
                swing: -2.4,
                turn: 0.0,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Inswing",
                pace: 1.0,
                swing: 2.4,
                turn: 0.0,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Slower",
                pace: 0.78,
                swing: -0.8,
                turn: 0.0,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
        ],
    },
    Style {
        name: "Seamer",
        kind: Bowler::Pace,
        kmh: (128.0, 138.0),
        swing: 0.4,
        away: 0.5,
        seam: 0.6,
        turn: 0.0,
        turn_away: 0.0,
        lengths: [0.08, 0.15, 0.5, 0.22, 0.05],
        lines: [0.12, 0.43, 0.3, 0.15],
        slower: 0.1,
        grips: &[
            Grip {
                name: "Leg cutter",
                pace: 0.94,
                swing: 0.0,
                turn: -0.8,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Off cutter",
                pace: 0.94,
                swing: 0.0,
                turn: 0.8,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Upright seam",
                pace: 1.0,
                swing: -0.3,
                turn: 0.0,
                seam: 0.5,
                kick: (1.0, 1.15),
            },
        ],
    },
    Style {
        name: "Off-spinner",
        kind: Bowler::Spin,
        kmh: (80.0, 90.0),
        swing: 0.3,
        away: 0.5,
        seam: 0.0,
        turn: 0.8,
        turn_away: 0.1,
        lengths: [0.03, 0.35, 0.5, 0.12, 0.0],
        lines: [0.22, 0.52, 0.19, 0.07],
        slower: 0.0,
        grips: &[
            Grip {
                name: "Off break",
                pace: 1.0,
                swing: -0.3,
                turn: 0.9,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Doosra",
                pace: 0.97,
                swing: 0.3,
                turn: -0.7,
                seam: 0.1,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Top spinner",
                pace: 0.96,
                swing: 0.0,
                turn: 0.0,
                seam: 0.1,
                kick: (1.2, 1.3),
            },
            Grip {
                name: "Arm ball",
                pace: 1.08,
                swing: -1.2,
                turn: 0.0,
                seam: 0.1,
                kick: (0.9, 1.0),
            },
        ],
    },
    Style {
        name: "Leg-spinner",
        kind: Bowler::Spin,
        kmh: (74.0, 86.0),
        swing: 0.3,
        away: 0.5,
        seam: 0.0,
        turn: 1.1,
        turn_away: 0.75,
        lengths: [0.05, 0.3, 0.4, 0.25, 0.0],
        lines: [0.25, 0.44, 0.22, 0.09],
        slower: 0.0,
        grips: &[
            Grip {
                name: "Leg break",
                pace: 1.0,
                swing: 0.3,
                turn: -1.2,
                seam: 0.15,
                kick: (1.0, 1.0),
            },
            Grip {
                name: "Googly",
                pace: 0.97,
                swing: -0.3,
                turn: 1.0,
                seam: 0.15,
                kick: (1.0, 1.1),
            },
            Grip {
                name: "Top spinner",
                pace: 0.96,
                swing: 0.0,
                turn: 0.0,
                seam: 0.1,
                kick: (1.2, 1.35),
            },
            Grip {
                name: "Flipper",
                pace: 1.18,
                swing: 0.0,
                turn: 0.0,
                seam: 0.1,
                kick: (0.6, 0.7),
            },
        ],
    },
];

impl Style {
    /// The attack's first bowler of `kind`.
    pub fn of(kind: Bowler) -> &'static Style {
        match kind {
            Bowler::Pace => &ATTACK[0],
            Bowler::Spin => &ATTACK[3],
        }
    }
}

const LENGTHS: [Length; 5] = [
    Length::Yorker,
    Length::Full,
    Length::Good,
    Length::Short,
    Length::Bouncer,
];
const LINES: [Line; 4] = [Line::WideOff, Line::Off, Line::Middle, Line::Leg];

/// A bad ball: a half-volley, short and wide, short and straight, or on the
/// pads.
const LOOSE: [(Length, Line, f32); 4] = [
    (Length::Full, Line::Off, 0.32),
    (Length::Short, Line::WideOff, 0.2),
    (Length::Short, Line::Middle, 0.35),
    (Length::Full, Line::Leg, 0.13),
];

impl Delivery {
    /// A ball from the attack's usual `bowler` to a `hand`ed batter.
    pub fn bowl(rng: &mut Rng, difficulty: Difficulty, bowler: Bowler, hand: Hand) -> Delivery {
        Delivery::bowled_by(
            rng,
            difficulty.bowling(false),
            Style::of(bowler),
            false,
            hand,
        )
    }

    /// A ball from `style`'s bowler to a `hand`ed batter, as well as
    /// `bowling` has it; at the `death`, the last overs, more yorkers and slower balls.
    pub fn bowled_by(
        rng: &mut Rng,
        bowling: Bowling,
        style: &'static Style,
        death: bool,
        hand: Hand,
    ) -> Delivery {
        let bowler = style.kind;
        let (length, line) = if rng.chance(bowling.loose) {
            let l = pick(rng, &LOOSE.map(|(a, b, w)| ((a, b), w)));
            (l.0, l.1)
        } else {
            let mut lengths = style.lengths;
            if death {
                lengths[0] += 0.3;
            }
            let length = pick(
                rng,
                &std::array::from_fn::<_, 5, _>(|k| (LENGTHS[k], lengths[k])),
            );
            let line = pick(
                rng,
                &std::array::from_fn::<_, 4, _>(|k| (LINES[k], style.lines[k])),
            );
            (length, line)
        };
        let movement = bowling.movement;
        let (z0, z1) = length.range(bowler);
        let (x0, x1) = line.range();
        let share = bowling.pace;
        let share = match bowler {
            Bowler::Pace => share,
            // Spinners lose less of their pace.
            Bowler::Spin => 1.0 - (1.0 - share) * 0.4,
        };
        let slower = style.slower + if death { 0.15 } else { 0.0 };
        let change = if rng.chance(slower) { 0.8 } else { 1.0 };
        let kmh = rng.range(style.kmh.0, style.kmh.1) * share * change;
        let either = |rng: &mut Rng, away: f32| if rng.chance(away) { -1.0 } else { 1.0 };
        let swing = rng.range(0.4, 1.6) * style.swing * movement * either(rng, style.away);
        let turn = match bowler {
            Bowler::Pace => normal(rng) * 0.4 * style.seam * movement,
            Bowler::Spin => {
                rng.range(0.6, 1.1) * style.turn * movement * either(rng, style.turn_away)
            }
        };
        let side = hand.side();
        let action = Action::default();
        let bounce = Vec2::new(rng.range(x0, x1) * side, rng.range(z0, z1));
        let ball = aim(
            release(bowler, action),
            bounce,
            kmh / 3.6,
            swing * side,
            turn * side,
        );
        let flight = Flight::fly(ball, 0.0, 3.0, |_, b| b.pos.z < KEEPER_Z);
        Delivery {
            bowler,
            style,
            length,
            line,
            kmh,
            ball,
            flight,
            field: placings(bowler, hand),
            grip: None,
            action,
            overstep: 0.0,
        }
    }

    /// The ball `style`'s bowler lets go as `release` to a `hand`ed batter,
    /// where the level forgives `window` seconds either side.
    pub fn released(
        rng: &mut Rng,
        style: &'static Style,
        release: Release,
        window: f32,
        hand: Hand,
    ) -> Delivery {
        let Release { grip, action, .. } = release;
        let bowler = style.kind;
        let bounce = release.lands(rng, bowler, window);
        let kmh = rng.range(style.kmh.0, style.kmh.1) * grip.pace;
        let swing = rng.range(0.8, 1.2) * grip.swing * hand.side();
        let turn = rng.range(0.8, 1.2) * grip.turn * action.arm.side() + normal(rng) * grip.seam;
        let kick = rng.range(grip.kick.0, grip.kick.1);
        let overstep = if rng.chance(release.no_ball()) {
            rng.range(0.1, 0.3)
        } else {
            0.0
        };
        let from = self::release(bowler, action) - Vec3::Z * overstep;
        let ball = Ball {
            kick,
            ..aim(from, bounce, kmh / 3.6, swing, turn)
        };
        let flight = Flight::fly(ball, 0.0, 3.0, |_, b| b.pos.z < KEEPER_Z);
        Delivery {
            bowler,
            style,
            length: Length::of(bowler, bounce.y),
            line: Line::of(bounce.x * hand.side()),
            kmh,
            ball,
            flight,
            field: placings(bowler, hand),
            grip: Some(grip),
            action,
            overstep,
        }
    }

    /// How a ball `style`'s bowler lets go as `release` to a `hand`ed batter
    /// is meant to go, with none of what luck does to it: and how it would if
    /// it came straight on off the pitch.
    pub fn meant(style: &Style, release: &Release, hand: Hand) -> [Flight; 2] {
        let Release { grip, action, .. } = release;
        let middle = |(least, most): (f32, f32)| (least + most) / 2.0;
        let ball = Ball {
            kick: middle(grip.kick),
            ..aim(
                self::release(style.kind, *action),
                release.spot,
                middle(style.kmh) * grip.pace / 3.6,
                grip.swing * hand.side(),
                grip.turn * action.arm.side(),
            )
        };
        [ball.turn, 0.0]
            .map(|turn| Flight::fly(Ball { turn, ..ball }, 0.0, 3.0, |_, b| b.pos.z < KEEPER_Z))
    }

    pub fn no_ball(&self) -> bool {
        self.overstep > 0.0
    }
}

/// Where a ball sent from `from` at `speed` first lands, aimed `yaw` off
/// straight down the pitch (+ toward +X) and `pitch` below level.
fn landing(from: Vec3, speed: f32, yaw: f32, pitch: f32, drift: f32) -> Vec2 {
    let mut ball = Ball::new(from, launch(speed, yaw, pitch));
    ball.drift = drift;
    for _ in 0..2000 {
        if let Some(at) = ball.step() {
            return Vec2::new(at.x, at.z);
        }
    }
    Vec2::new(ball.pos.x, ball.pos.z)
}

fn launch(speed: f32, yaw: f32, pitch: f32) -> Vec3 {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    Vec3::new(sy * cp, -sp, -cy * cp) * speed
}

/// The ball that leaves `from` at `speed`, swinging by `drift`, and first
/// lands on `bounce` (x, z), turning by `turn` there.
pub fn aim(from: Vec3, bounce: Vec2, speed: f32, drift: f32, turn: f32) -> Ball {
    let d = bounce - Vec2::new(from.x, from.z);
    let mut yaw = d.x.atan2(-d.y);
    let mut pitch = from.y.atan2(d.length());
    const H: f32 = 1e-3;
    for _ in 0..16 {
        let at = landing(from, speed, yaw, pitch, drift);
        let err = bounce - at;
        if err.length() < 5e-4 {
            break;
        }
        let dy = (landing(from, speed, yaw + H, pitch, drift) - at) / H;
        let dp = (landing(from, speed, yaw, pitch + H, drift) - at) / H;
        let det = dy.x * dp.y - dp.x * dy.y;
        if det.abs() < 1e-9 {
            break;
        }
        let step_yaw = (err.x * dp.y - dp.x * err.y) / det;
        let step_pitch = (dy.x * err.y - err.x * dy.y) / det;
        yaw += step_yaw.clamp(-0.05, 0.05);
        pitch += step_pitch.clamp(-0.05, 0.05);
    }
    Ball {
        drift,
        turn,
        ..Ball::new(from, launch(speed, yaw, pitch))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_puts_the_ball_where_it_was_aimed() {
        for (speed, drift, bounce) in [
            (40.0, 0.0, Vec2::new(0.0, 5.0)),
            (42.0, 2.0, Vec2::new(-0.2, 1.0)),
            (38.0, -1.5, Vec2::new(0.15, 10.5)),
            (38.0, 0.5, Vec2::new(0.1, 13.0)),
            // Full tosses, which would land behind the stumps.
            (40.0, 1.0, Vec2::new(-0.2, -4.0)),
            (20.0, 0.3, Vec2::new(0.2, -4.0)),
            (23.0, 0.3, Vec2::new(-0.1, 3.0)),
        ] {
            let ball = aim(
                release(Bowler::Pace, Action::default()),
                bounce,
                speed,
                drift,
                0.0,
            );
            let flight = Flight::fly(ball, 0.0, 3.0, |_, b| b.bounces > 0);
            let (_, at) = flight.bounces[0];
            let miss = Vec2::new(at.x, at.z).distance(bounce);
            assert!(miss < 0.05, "aimed at {bounce}, landed {at} ({speed} m/s)");
        }
    }

    #[test]
    fn deliveries_reach_the_batter_at_their_pace_and_are_reproducible() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for i in 0..40 {
            let bowler = if i % 2 == 0 {
                Bowler::Pace
            } else {
                Bowler::Spin
            };
            let d = Delivery::bowl(&mut a, Difficulty::Hard, bowler, Hand::Right);
            assert_eq!(
                d,
                Delivery::bowl(&mut b, Difficulty::Hard, bowler, Hand::Right)
            );
            let t = d.flight.crossing(1.0, 0.0).expect("it reaches the batter");
            let average = (release(bowler, Action::default()).z - 1.0) / t * 3.6;
            assert!(
                average > d.kmh * 0.6 && average < d.kmh,
                "{:?} at {} km/h averages {average}",
                d.length,
                d.kmh
            );
        }
    }

    const WINDOW: f32 = 0.11;

    /// Where 400 balls aimed at (-0.1, 5) and let go `late` landed, and how
    /// many were no-balls.
    fn let_go(style: &'static Style, late: Option<f32>) -> (Vec<Vec2>, usize) {
        let release = Release {
            spot: Vec2::new(-0.1, 5.0),
            grip: &style.grips[0],
            action: Action::default(),
            late,
        };
        let mut rng = Rng::new(3);
        let balls: Vec<Delivery> = (0..400)
            .map(|_| Delivery::released(&mut rng, style, release, WINDOW, Hand::Right))
            .collect();
        let landed = balls.iter().filter_map(|d| d.flight.first_bounce(0.0));
        let landed = landed.map(|(_, at)| Vec2::new(at.x, at.z)).collect();
        (landed, balls.iter().filter(|d| d.no_ball()).count())
    }

    fn mean_and_spread(at: &[Vec2]) -> (Vec2, Vec2) {
        let n = at.len() as f32;
        let mean = at.iter().sum::<Vec2>() / n;
        let var = at.iter().map(|p| (*p - mean) * (*p - mean)).sum::<Vec2>() / n;
        (mean, Vec2::new(var.x.sqrt(), var.y.sqrt()))
    }

    #[test]
    fn early_goes_further_late_falls_short_and_a_miss_strays() {
        for style in &ATTACK {
            let on = |late| mean_and_spread(&let_go(style, Some(late)).0);
            let (right, tight) = on(0.0);
            assert!(right.distance(Vec2::new(-0.1, 5.0)) < 0.1, "{right}");
            let (early, loose) = on(-0.15);
            assert!(early.y < right.y - 1.0, "{early}");
            assert!(loose.x > tight.x * 1.5 && loose.y > tight.y * 1.5);
            let (late, loose) = on(0.15);
            assert!(late.y > right.y + 1.0, "{late}");
            assert!(loose.x > tight.x * 1.5 && loose.y > tight.y * 1.5);
        }
    }

    #[test]
    fn oversteps_are_rare_on_time_commoner_late_and_certain_if_never_let_go() {
        let n = |late| let_go(&ATTACK[0], late).1;
        let (on, late) = (n(Some(0.0)), n(Some(LATEST)));
        assert!((1..=20).contains(&on), "{on} of 400");
        assert!((80..=160).contains(&late), "{late} of 400");
        assert_eq!(n(None), 400);
    }

    #[test]
    fn a_ball_let_go_far_too_soon_is_a_full_toss_the_batter_can_reach() {
        let mut rng = Rng::new(5);
        for style in &ATTACK {
            let release = Release {
                spot: Vec2::new(0.0, 3.0),
                grip: &style.grips[0],
                action: Action::default(),
                late: Some(-0.6),
            };
            let d = Delivery::released(&mut rng, style, release, WINDOW, Hand::Right);
            assert_eq!(d.length, Length::FullToss);
            let y = d.flight.at(d.flight.crossing(1.2, 0.0).unwrap()).y;
            assert!((0.2..1.2).contains(&y), "{}: {y} high", style.name);
        }
    }

    #[test]
    fn each_grip_does_what_it_says() {
        let grip = |style: usize, name: &str| {
            let style = &ATTACK[style];
            let grip = style.grips.iter().find(|g| g.name == name).expect(name);
            let release = Release {
                spot: Vec2::new(0.0, 4.0),
                grip,
                action: Action::default(),
                late: Some(0.0),
            };
            let mut rng = Rng::new(8);
            let mut sum = Vec3::ZERO;
            for _ in 0..200 {
                let d = Delivery::released(&mut rng, style, release, WINDOW, Hand::Right);
                let (_, pitched) = d.flight.first_bounce(0.0).unwrap();
                let at = d.flight.crossing(0.0, 0.0).unwrap();
                let past = d.flight.at(at);
                // How it left the pitch, how high it passed, how soon.
                sum += Vec3::new((past.x - pitched.x) / pitched.z, past.y, at) / 200.0;
            }
            sum
        };
        assert!(grip(4, "Leg break").x < grip(4, "Googly").x);
        assert!(grip(3, "Off break").x > grip(3, "Doosra").x);
        assert!(grip(2, "Leg cutter").x < grip(2, "Off cutter").x);
        assert!(grip(1, "Outswing").x < grip(1, "Inswing").x);
        assert!(grip(4, "Top spinner").y > grip(4, "Leg break").y);
        assert!(grip(4, "Flipper").y < grip(4, "Leg break").y);
        assert!(grip(4, "Flipper").z < grip(4, "Leg break").z);
        assert!(grip(0, "Slower").z > grip(0, "Fast").z);
    }

    #[test]
    fn a_left_arm_turns_it_the_other_way_and_each_side_of_the_stumps_is_its_own() {
        let style = &ATTACK[4];
        let turned = |arm: Hand, around: bool| {
            let release = Release {
                spot: Vec2::new(0.0, 4.0),
                grip: &style.grips[0],
                action: Action { arm, around },
                late: Some(0.0),
            };
            let d = Delivery::released(&mut Rng::new(2), style, release, WINDOW, Hand::Right);
            assert!(d.flight.first_bounce(0.0).unwrap().1.x.abs() < 0.3);
            (d.ball.turn, d.ball.pos.x)
        };
        let (right, over) = turned(Hand::Right, false);
        let (left, left_over) = turned(Hand::Left, false);
        assert!(right < 0.0 && left > 0.0);
        assert!((over + left_over).abs() < 1e-6, "mirrored");
        let (_, around) = turned(Hand::Right, true);
        assert!(over < 0.0 && around > 0.7, "{over} {around}");
    }
}
