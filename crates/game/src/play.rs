//! One ball, start to finish: the stroke, if any, then what the pads, the
//! stumps, and the field make of it.

use glam::{Vec2, Vec3};

use crate::ball::{Ball, DT, Flight};
use crate::delivery::Delivery;
use crate::difficulty::{Difficulty, Tolerance};
use crate::fielding::{self, Chase, Fate, Role, Skill};
use crate::ground::POPPING;
use crate::rand::Rng;
use crate::running::{self, Aim, End, Leg, Throw};
use crate::shot::{self, Shot, Stroked};
use crate::stance::{Hand, Stance};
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
            Outcome::Out(Dismissal::RunOut { runs }) => u16::from(runs),
            Outcome::Dot | Outcome::Out(_) => 0,
        }
    }
}

/// What makes a ball one more run, and not one of the over's. The game bowls
/// none itself: only a player who bowls does.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Extra {
    NoBall,
    Wide,
}

/// Who was run out, and where.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct RunOut {
    /// Whether it was the batter who had faced the ball.
    pub striker: bool,
    pub end: End,
}

/// How far from the middle stump a ball no bat met may pass the crease: on the
/// off side, and to leg, where it need only miss the pads.
const WIDE_OFF: f32 = 0.95;
const WIDE_LEG: f32 = 0.55;

/// Whether `delivery`, left or missed, went by too wide to play.
fn wide(delivery: &Delivery, hand: Hand) -> bool {
    let flight = &delivery.flight;
    delivery.grip.is_some()
        && flight.crossing(POPPING, 0.0).is_some_and(|t| {
            let x = flight.at(t).x * hand.side();
            !(-WIDE_OFF..=WIDE_LEG).contains(&x)
        })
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
    /// What it is besides, if not a fair ball.
    pub extra: Option<Extra>,
    /// The fielder who went after it.
    pub chase: Option<Chase>,
    /// Who put a chance down.
    pub dropped: Vec<usize>,
    /// Until when a run can be called, for a ball off the bat: it is caught
    /// then, over the rope, or back at the stumps.
    pub live: Option<f32>,
    /// How it came back from the field.
    pub throw: Option<Throw>,
    /// The runs the batters set off on.
    pub legs: Vec<Leg>,
    /// When the ball is dead.
    pub dead: f32,
}

impl Played {
    /// The ball as it goes with runs called at these times, in order: the
    /// same ball, whatever was called before.
    pub fn call(&mut self, calls: &[f32]) {
        let Some(live) = self.live else { return };
        let Some(throw) = &self.throw else {
            // A catch or a boundary, whatever they run.
            self.legs = running::legs(live, calls);
            return;
        };
        let ran = running::ran(throw, calls);
        self.outcome = match (ran.out, ran.runs) {
            (true, runs) => Outcome::Out(Dismissal::RunOut { runs }),
            (false, 0) => Outcome::Dot,
            (false, runs) => Outcome::Runs(runs),
        };
        self.dead = ran.dead + if ran.out { LINGER } else { SETTLE };
        self.legs = ran.legs;
    }

    /// Until when a run can be called, as things stand.
    pub fn callable(&self) -> Option<f32> {
        match &self.throw {
            Some(throw) if self.legs.is_empty() => Some(throw.released),
            _ => self.live,
        }
    }

    /// The throw as it is seen. Nobody shies at the stumps with both batters
    /// home: it goes to whoever stands over them, or is kept if that is the
    /// one who has the ball.
    pub fn thrown(&self) -> Option<Throw> {
        let mut throw = self.throw?;
        let ran_out = matches!(self.outcome, Outcome::Out(Dismissal::RunOut { .. }));
        let mut going = self.legs.iter().filter(|l| l.start <= throw.released);
        if ran_out || going.any(|l| l.end + CLOSE > throw.arrives) {
            return Some(throw);
        }
        let over = match throw.end {
            End::Striker => Role::Keeper,
            End::Bowler => Role::Bowler,
        };
        if self
            .chase
            .is_some_and(|c| self.delivery.field[c.by].role == over)
        {
            return None;
        }
        if throw.aim == Aim::Direct {
            throw.aim = Aim::Taken;
        }
        Some(throw)
    }

    /// Who was run out. Once they have crossed it is the one running to the
    /// broken wicket, and before that the one who left it.
    pub fn run_out(&self) -> Option<RunOut> {
        let Outcome::Out(Dismissal::RunOut { runs }) = self.outcome else {
            return None;
        };
        let (throw, leg) = (self.throw?, self.legs.last()?);
        let crossed = throw.done() >= leg.halfway();
        // The striker sets out for the bowler's end, and turns after each run.
        let to = [End::Bowler, End::Striker][usize::from(runs % 2)];
        Some(RunOut {
            striker: (to == throw.end) == crossed,
            end: throw.end,
        })
    }

    /// When a throw puts a wicket down, and at which end: one that hits, or
    /// that the keeper or bowler takes to run somebody out.
    pub fn run_out_at(&self) -> Option<(f32, End)> {
        let throw = self.thrown().filter(|t| {
            t.aim == Aim::Direct || matches!(self.outcome, Outcome::Out(Dismissal::RunOut { .. }))
        })?;
        Some((throw.done(), throw.end))
    }
}

/// How near a batter's getting home has to be to the throw's, in seconds, for
/// it to be aimed at the stumps.
const CLOSE: f32 = 0.5;
/// How long a dead ball lingers on screen before the replay.
const LINGER: f32 = 0.6;
/// And one that is back, with nobody out.
const SETTLE: f32 = 0.2;

/// The longest a six is watched past the rope before it is called.
const SIX_WAIT: f32 = 3.0;

/// `delivery` met by `shot` from `stance`, as `difficulty` judges.
pub fn play(
    delivery: &Delivery,
    stance: Stance,
    shot: Option<Shot>,
    difficulty: Difficulty,
    rng: &mut Rng,
) -> Played {
    let level = (difficulty.tolerance(), difficulty.fielding());
    play_with(delivery, stance, shot, level, rng)
}

/// The same, by a batter with this much room, to a side that fields this well.
pub fn play_with(
    delivery: &Delivery,
    stance: Stance,
    shot: Option<Shot>,
    (tolerance, skill): (Tolerance, Skill),
    rng: &mut Rng,
) -> Played {
    let flight = &delivery.flight;
    let stroked = shot.map(|s| shot::play(flight, &stance, s, tolerance, rng));
    let hit = stroked.and_then(|s| s.hit);
    // A bat that finds the ball is in front of the pads, or the legs are
    // back and across out of its way.
    let pads = if hit.is_some() {
        None
    } else {
        umpire::hits_pads(flight, &stance, 0.0, f32::INFINITY)
    };
    let no_ball = delivery.no_ball();
    // Off a no-ball only a run out counts.
    let out = |how| {
        if no_ball {
            Outcome::Dot
        } else {
            Outcome::Out(how)
        }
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
        extra: no_ball.then_some(Extra::NoBall),
        chase: None,
        dropped: Vec::new(),
        live: None,
        throw: None,
        legs: Vec::new(),
        dead: flight.end(),
    };
    match (hit, pads) {
        (Some(hit), None) => {
            let ball = Ball {
                bounces: 1,
                ..Ball::new(hit.point, hit.vel)
            };
            let off = Flight::fly(ball, hit.at, 15.0, |_, _| false);
            played.bat = Some(hit.at);
            if let Some(t) = umpire::hits_stumps(&off, hit.at) {
                // Played on.
                let rest = deflected(&off, t, rng);
                played.path = flight.then(hit.at, off.then(t, rest));
                played.stumps = Some(t);
                played.outcome = out(Dismissal::Bowled);
                played.dead = t + LINGER;
                return played;
            }
            let fielders = delivery.field;
            let mut dropped = Vec::new();
            let (fate, chase) =
                fielding::field(&off, hit.at, &fielders, skill, rng, |k| dropped.push(k));
            let fate = match fate {
                Fate::Caught { by, at } if no_ball => {
                    let to = off.at(at);
                    let moved = Vec2::new(to.x, to.z).distance(fielders[by].at);
                    Fate::Fielded { by, at, moved }
                }
                fate => fate,
            };
            played.dropped = dropped;
            played.chase = chase;
            let (outcome, end) = match fate {
                Fate::Caught { by, at } => (Outcome::Out(Dismissal::Caught { by }), at),
                Fate::Boundary { six: true, at } => {
                    // Not before it has come down in the crowd.
                    let lands = off.first_bounce(at).map_or(at, |(t, _)| t);
                    (Outcome::Six, (lands + 0.3).clamp(at + 1.0, at + SIX_WAIT))
                }
                Fate::Boundary { six: false, at } => (Outcome::Four, at + 1.0),
                Fate::Fielded { at, .. } => (Outcome::Dot, at),
            };
            if let Fate::Fielded { by, at, moved } = fate {
                let over = match fielders[by].role {
                    Role::Keeper => Some(End::Striker),
                    Role::Bowler => Some(End::Bowler),
                    _ => None,
                };
                let skill = (skill.pace, skill.hands);
                played.throw = Some(running::throw_in(off.at(at), at, moved, over, skill, rng));
            }
            played.live = Some(match (fate, &played.throw) {
                (_, Some(throw)) => throw.done(),
                (Fate::Caught { at, .. } | Fate::Boundary { at, .. }, _) => at,
                _ => end,
            });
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
            played.call(&[]);
        }
        (_, Some(t)) => {
            played.pads = Some(t);
            let offered = shot.is_some();
            played.outcome = if umpire::lbw(flight, stance.hand, t, offered) {
                out(Dismissal::Lbw)
            } else {
                Outcome::Dot
            };
            played.path = flight.then(t, deflected(flight, t, rng));
            played.dead = t + LINGER + 0.6;
        }
        (None, None) => {
            if let Some(t) = umpire::hits_stumps(flight, 0.0) {
                played.stumps = Some(t);
                played.outcome = out(Dismissal::Bowled);
                played.path = flight.then(t, deflected(flight, t, rng));
                played.dead = t + LINGER + 0.6;
            } else if !no_ball && wide(delivery, stance.hand) {
                played.extra = Some(Extra::Wide);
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
                            how: crate::shot::Manner::FULL,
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
    fn a_boundary_or_a_catch_stands_whatever_was_run_and_calling_never_draws_again() {
        let stance = Stance::new(Hand::Right);
        let (mut fielded, mut other) = (0, 0);
        for seed in 0..60 {
            let d = ball_at(-0.12, 3.0, 132.0);
            let shot = press(&d, &stance, Key::Right, false, 0.03);
            let first = play(
                &d,
                stance,
                Some(shot),
                Difficulty::Hard,
                &mut Rng::new(seed),
            );
            let (Some(hit), Some(live)) = (first.bat, first.live) else {
                continue;
            };
            let mut p = first.clone();
            for calls in [
                vec![hit + 0.5],
                vec![hit + 0.5, hit + 2.5],
                vec![live - 0.1],
                vec![],
            ] {
                p.call(&calls);
                assert_eq!(p.throw, first.throw);
                if first.throw.is_none() {
                    assert_eq!(p.outcome, first.outcome);
                    assert_eq!(p.dead, first.dead);
                    other += 1;
                } else {
                    fielded += 1;
                }
            }
            assert_eq!(p, first, "with no calls it is as it was");
        }
        assert!(fielded > 0 && other > 0, "{fielded} {other}");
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

    #[test]
    fn a_no_ball_is_never_bowled_lbw_or_caught_but_may_be_run_out() {
        let stance = Stance::new(Hand::Right);
        let (mut wickets, mut thrown, mut run_out) = (0, 0, 0);
        for seed in 0..300 {
            let x = [-0.12, 0.05, -0.3][seed as usize % 3];
            let mut d = ball_at(x, [3.0, 7.5][seed as usize % 2], 132.0);
            let late = (seed % 11) as f32 * 0.03 - 0.15;
            let shot = press(&d, &stance, Key::ALL[seed as usize % 2], false, late);
            let shot = (seed % 5 != 0).then_some(shot);
            let go = |d: &Delivery| play(d, stance, shot, Difficulty::Hard, &mut Rng::new(seed));
            let fair = go(&d);
            d.overstep = 0.2;
            let mut p = go(&d);
            assert_eq!(p.extra, Some(Extra::NoBall));
            assert!(!matches!(p.outcome, Outcome::Out(_)), "{:?}", p.outcome);
            if matches!(fair.outcome, Outcome::Out(_)) {
                wickets += 1;
                assert_eq!(
                    (p.bat, p.pads, p.stumps),
                    (fair.bat, fair.pads, fair.stumps)
                );
            }
            if let (Outcome::Out(Dismissal::Caught { .. }), Some(live)) = (fair.outcome, p.live) {
                assert!(p.throw.is_some());
                thrown += 1;
                p.call(&[live - 0.5]);
                run_out += usize::from(matches!(p.outcome, Outcome::Out(_)));
            }
        }
        assert!(
            wickets > 20 && thrown > 5 && run_out > 0,
            "{wickets} {thrown} {run_out}"
        );
    }

    #[test]
    fn a_player_s_ball_out_of_reach_is_wide_unless_it_is_hit_or_hits() {
        let stance = Stance::new(Hand::Right);
        let left = |x: f32, theirs: bool| {
            let mut d = ball_at(x, 5.0, 130.0);
            d.grip = theirs.then_some(&d.style.grips[0]);
            play(&d, stance, None, Difficulty::Medium, &mut Rng::new(1)).extra
        };
        assert_eq!(left(-1.3, true), Some(Extra::Wide));
        assert_eq!(left(0.9, true), Some(Extra::Wide));
        assert_eq!(left(-0.4, true), None);
        assert_eq!(left(0.05, true), None, "on the pads");
        assert_eq!(left(-1.3, false), None, "the game's own bowlers bowl none");
    }
}
