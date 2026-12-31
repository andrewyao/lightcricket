//! What the bowler sends down: its pace, where it pitches, and how it
//! moves, and the release that puts it there.

use crate::fielding::{Fielder, placings};
use glam::{Vec2, Vec3};

use crate::ball::{Ball, Flight};
use crate::difficulty::Difficulty;
use crate::rand::{Rng, normal, pick};
use crate::stance::Hand;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Bowler {
    Pace,
    Spin,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Length {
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
}

/// Where the bowler lets go: right-arm over the wicket.
pub fn release(bowler: Bowler) -> Vec3 {
    match bowler {
        Bowler::Pace => Vec3::new(-0.25, 2.2, 18.8),
        Bowler::Spin => Vec3::new(-0.3, 1.95, 19.1),
    }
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
}

/// The attack, five bowlers of two overs each.
pub const ATTACK: [Style; 5] = [
    Style {
        name: "Opening quick",
        kind: Bowler::Pace,
        kmh: (136.0, 148.0),
        swing: 1.0,
        away: 0.8,
        seam: 0.3,
        turn: 0.0,
        turn_away: 0.0,
        lengths: [0.1, 0.2, 0.4, 0.2, 0.1],
        lines: [0.18, 0.42, 0.28, 0.12],
        slower: 0.05,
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
        Delivery::bowled_by(rng, difficulty, Style::of(bowler), false, hand)
    }

    /// A ball from `style`'s bowler to a `hand`ed batter, as `difficulty`
    /// bowls; at the `death`, the last overs, more yorkers and slower balls.
    pub fn bowled_by(
        rng: &mut Rng,
        difficulty: Difficulty,
        style: &'static Style,
        death: bool,
        hand: Hand,
    ) -> Delivery {
        let bowler = style.kind;
        let (length, line) = if rng.chance(difficulty.loose()) {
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
        let movement = difficulty.movement();
        let (z0, z1) = length.range(bowler);
        let (x0, x1) = line.range();
        let share = difficulty.pace_share();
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
        let bounce = Vec2::new(rng.range(x0, x1) * side, rng.range(z0, z1));
        let ball = aim(
            release(bowler),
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
        }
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
            (23.0, 0.3, Vec2::new(-0.1, 3.0)),
        ] {
            let ball = aim(release(Bowler::Pace), bounce, speed, drift, 0.0);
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
            let average = (release(bowler).z - 1.0) / t * 3.6;
            assert!(
                average > d.kmh * 0.6 && average < d.kmh,
                "{:?} at {} km/h averages {average}",
                d.length,
                d.kmh
            );
        }
    }
}
