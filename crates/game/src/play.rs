//! One ball, start to finish: the stroke, if any, then what the pads, the
//! stumps, and the field make of it.

use glam::Vec3;

use crate::ball::{Ball, DT, Flight};
use crate::delivery::Delivery;
use crate::difficulty::Difficulty;
use crate::fielding::{self, Chase, Fate};
use crate::ground::{self, ROPE};
use crate::rand::Rng;
use crate::shot::{self, Shot, Stroke, Stroked};
use crate::stance::Stance;
use crate::umpire::{self, Dismissal};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    Dot,
    Runs(u8),
    Four,
    Six,
    Out(Dismissal),
}

impl Outcome {
    pub fn runs(self) -> u16 {
        match self {
            Outcome::Runs(n) => u16::from(n),
            Outcome::Four => 4,
            Outcome::Six => 6,
            Outcome::Dot | Outcome::Out(_) => 0,
        }
    }
}

/// A ball, played out.
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    pub delivery: Delivery,
    pub stance: Stance,
    pub stroked: Option<Stroked>,
    /// The ball as it went: from the hand to dead.
    pub path: Flight,
    /// When it struck the bat, the pads, or the stumps.
    pub bat: Option<f32>,
    pub pads: Option<f32>,
    pub stumps: Option<f32>,
    pub outcome: Outcome,
    /// The fielder who went after it.
    pub chase: Option<Chase>,
    /// Who put a chance down.
    pub dropped: Vec<usize>,
    /// When the ball is dead.
    pub dead: f32,
}

/// How long a dead ball lingers on screen before the replay.
const LINGER: f32 = 0.6;

/// `delivery` met by `shot` from `stance`, as `difficulty` judges.
pub fn play(
    delivery: &Delivery,
    stance: Stance,
    shot: Option<Shot>,
    difficulty: Difficulty,
    rng: &mut Rng,
) -> Played {
    let flight = &delivery.flight;
    let stroked = shot.map(|s| shot::play(flight, &stance, s, difficulty.tolerance(), rng));
    let hit = stroked.and_then(|s| s.hit);
    // Back and across for a cut, pull or hook, the legs are out of the
    // ball's way: it reaches the bat first.
    let back = stroked
        .is_some_and(|s| matches!(s.stroke, Stroke::SquareCut | Stroke::Pull | Stroke::Hook));
    let pads = if back && hit.is_some() {
        None
    } else {
        umpire::hits_pads(flight, &stance, 0.0, hit.map_or(f32::INFINITY, |h| h.at))
    };
    let mut played = Played {
        delivery: delivery.clone(),
        stance,
        stroked,
        path: flight.clone(),
        bat: None,
        pads: None,
        stumps: None,
        outcome: Outcome::Dot,
        chase: None,
        dropped: Vec::new(),
        dead: flight.end(),
    };
    match (hit, pads) {
        (Some(hit), None) => {
            let ball = Ball {
                bounces: 1,
                ..Ball::new(hit.point, hit.vel)
            };
            let off = Flight::fly(ball, hit.at, 15.0, |_, b| {
                ground::from_centre(b.pos) > ROPE + 3.0
            });
            played.bat = Some(hit.at);
            if let Some(t) = umpire::hits_stumps(&off, hit.at) {
                // Played on.
                let rest = deflected(&off, t, rng);
                played.path = flight.then(hit.at, off.then(t, rest));
                played.stumps = Some(t);
                played.outcome = Outcome::Out(Dismissal::Bowled);
                played.dead = t + LINGER;
                return played;
            }
            let fielders = delivery.field;
            let mut dropped = Vec::new();
            let (fate, chase) =
                fielding::field(&off, hit.at, &fielders, difficulty.fielding(), rng, |k| {
                    dropped.push(k)
                });
            played.dropped = dropped;
            played.chase = chase;
            let (outcome, end) = match fate {
                Fate::Caught { by, at } => (Outcome::Out(Dismissal::Caught { by }), at),
                Fate::Boundary { six, at } => {
                    (if six { Outcome::Six } else { Outcome::Four }, at + 1.0)
                }
                Fate::Fielded { runs: 0, at, .. } => (Outcome::Dot, at),
                Fate::Fielded { runs, at, .. } => (Outcome::Runs(runs), at),
            };
            played.outcome = outcome;
            // A caught or fielded ball stays in the hand.
            let held = match fate {
                Fate::Boundary { .. } => off,
                _ => {
                    let keep = (((end - off.start) / DT) as usize + 1).min(off.samples.len());
                    Flight {
                        samples: off.samples[..keep].to_vec(),
                        bounces: off
                            .bounces
                            .iter()
                            .copied()
                            .filter(|&(b, _)| b <= end)
                            .collect(),
                        ..off
                    }
                }
            };
            played.path = flight.then(hit.at, held);
            played.dead = end + LINGER;
        }
        (_, Some(t)) => {
            played.pads = Some(t);
            let offered = shot.is_some();
            played.outcome = if umpire::lbw(flight, stance.hand, t, offered) {
                Outcome::Out(Dismissal::Lbw)
            } else {
                Outcome::Dot
            };
            played.path = flight.then(t, deflected(flight, t, rng));
            played.dead = t + LINGER + 0.6;
        }
        (None, None) => {
            if let Some(t) = umpire::hits_stumps(flight, 0.0) {
                played.stumps = Some(t);
                played.outcome = Outcome::Out(Dismissal::Bowled);
                played.path = flight.then(t, deflected(flight, t, rng));
                played.dead = t + LINGER + 0.6;
            }
        }
    }
    played
}

/// The ball knocked off course at `t`: it loses most of its pace and
/// bobbles away.
fn deflected(flight: &Flight, t: f32, rng: &mut Rng) -> Flight {
    let i = (((t - flight.start) / DT).floor() as usize).min(flight.samples.len() - 1);
    let v = flight.vel(flight.time(i));
    let vel = Vec3::new(rng.range(-1.5, 1.5), v.y.abs() * 0.2 + 0.6, -v.z * 0.12);
    let ball = Ball {
        bounces: 1,
        ..Ball::new(flight.samples[i], vel)
    };
    Flight::fly(ball, flight.time(i), 4.0, |_, _| false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::tests::{ball_at, press};
    use crate::shot::{Key, Shot};
    use crate::stance::Hand;

    #[test]
    fn a_missed_straight_ball_is_bowled() {
        let d = ball_at(-0.09, 3.0, 130.0);
        let stance = Stance::new(Hand::Right);
        let early = press(&d, &stance, Key::Right, false, -0.6);
        let p = play(
            &d,
            stance,
            Some(early),
            Difficulty::Medium,
            &mut Rng::new(1),
        );
        assert_eq!(p.outcome, Outcome::Out(Dismissal::Bowled));
        assert_eq!(p.bat, None);
    }

    #[test]
    fn on_the_line_on_the_right_side_is_six_every_time() {
        let stance = Stance::new(Hand::Right);
        for (x, z, kmh) in [(-0.12, 2.5, 125.0), (-0.3, 5.0, 135.0), (0.05, 9.0, 140.0)] {
            let d = ball_at(x, z, kmh);
            let (at, best) = crate::shot::ideal(&d.flight, &stance).expect("it comes");
            let key = *Key::ALL
                .iter()
                .find(|k| k.strokes(Hand::Right).contains(&best))
                .expect("a key plays it");
            let wrong = *Key::ALL.iter().find(|&&k| k != key).expect("two keys");
            for difficulty in Difficulty::ALL {
                for seed in 0..10 {
                    let go = |key: Key, late: f32| {
                        let shot = Shot {
                            key,
                            soft: false,
                            pressed: at + late,
                        };
                        play(&d, stance, Some(shot), difficulty, &mut Rng::new(seed))
                    };
                    let p = go(key, 0.0);
                    assert_eq!(p.outcome, Outcome::Six, "{best:?} {difficulty:?} {seed}");
                    assert!(p.stroked.is_some_and(|s| s.perfect));
                    // The wrong side, or off the line, is no sure six. (The
                    // straight drive is on both sides.)
                    if !wrong.strokes(Hand::Right).contains(&best) {
                        assert!(!go(wrong, 0.0).stroked.is_some_and(|s| s.perfect));
                    }
                    let off = difficulty.tolerance().perfect + 0.01;
                    assert!(!go(key, off).stroked.is_some_and(|s| s.perfect));
                }
            }
        }
    }

    #[test]
    fn a_ball_left_on_the_pads_in_line_is_lbw() {
        let d = ball_at(0.05, 4.0, 125.0);
        let p = play(
            &d,
            Stance::new(Hand::Right),
            None,
            Difficulty::Medium,
            &mut Rng::new(1),
        );
        assert_eq!(p.outcome, Outcome::Out(Dismissal::Lbw));
    }

    #[test]
    fn the_same_seed_plays_the_same_ball() {
        let d = ball_at(-0.12, 3.0, 132.0);
        let stance = Stance::new(Hand::Right);
        let shot = press(&d, &stance, Key::Right, false, 0.01);
        let a = play(&d, stance, Some(shot), Difficulty::Hard, &mut Rng::new(9));
        let b = play(&d, stance, Some(shot), Difficulty::Hard, &mut Rng::new(9));
        assert_eq!(a, b);
    }
}
