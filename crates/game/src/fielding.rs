//! The field: who stands where, who catches it, who stops it, and the
//! runs the batters take meanwhile.

use glam::{Vec2, Vec3};

use crate::ball::Flight;
use crate::delivery::Bowler;
use crate::ground::{self, PITCH, ROPE};
use crate::rand::Rng;
use crate::stance::Hand;

/// What a fielder is there for, and so whether the field moves them.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Keeper,
    /// In the follow-through.
    Bowler,
    /// Slips and short leg, waiting on an edge or a bat-pad.
    Close,
    /// In the ring or the deep, set to where the batter scores.
    Field,
}

/// A fielder, as a right-hander's field has them (x, z).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Fielder {
    pub name: &'static str,
    pub at: Vec2,
    /// Where they stood for the ball before: they walk across from it.
    pub from: Vec2,
    pub role: Role,
}

impl Fielder {
    pub fn keeper(&self) -> bool {
        self.role == Role::Keeper
    }
}

const fn fielder(name: &'static str, x: f32, z: f32, role: Role) -> Fielder {
    Fielder {
        name,
        at: Vec2::new(x, z),
        from: Vec2::new(x, z),
        role,
    }
}

const fn fielding(name: &'static str, x: f32, z: f32) -> Fielder {
    fielder(name, x, z, Role::Field)
}

/// The keeper first, the bowler, in the follow-through, last.
const PACE_FIELD: [Fielder; 11] = [
    fielder("keeper", -0.4, -13.0, Role::Keeper),
    fielder("first slip", -1.9, -13.6, Role::Close),
    fielder("second slip", -3.5, -13.8, Role::Close),
    fielding("point", -20.0, 1.0),
    fielding("cover", -20.0, 14.0),
    fielding("mid-off", -8.0, 28.0),
    fielding("mid-on", 8.0, 28.0),
    fielding("midwicket", 21.0, 15.0),
    fielding("deep square leg", 50.0, 2.0),
    fielding("fine leg", 16.0, -45.0),
    fielder("bowler", -1.2, 14.5, Role::Bowler),
];

/// Past the powerplay, the second slip goes back to the cover boundary.
const DEEP_COVER: Fielder = fielding("deep cover", -44.0, 36.0);

const SPIN_FIELD: [Fielder; 11] = [
    fielder("keeper", -0.35, -1.1, Role::Keeper),
    fielder("slip", -1.4, -2.4, Role::Close),
    fielding("deep cover", -44.0, 36.0),
    fielding("point", -19.0, 2.0),
    fielding("cover", -19.0, 15.0),
    fielding("mid-off", -9.0, 28.0),
    fielding("mid-on", 9.0, 28.0),
    fielding("midwicket", 20.0, 16.0),
    fielding("deep square leg", 50.0, 0.0),
    fielding("long-on", 16.0, 62.0),
    fielder("bowler", -1.0, 16.5, Role::Bowler),
];

/// Where one stroke went, as a right-hander's field sees it: its angle
/// from straight down the ground (+ toward leg), and the runs it made.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Scored {
    pub angle: f32,
    pub runs: u8,
}

impl Scored {
    /// The stroke that sent the ball off at `vel`, for a `hand`ed batter.
    pub fn new(vel: Vec3, hand: Hand, runs: u8) -> Scored {
        Scored {
            angle: (vel.x * hand.side()).atan2(vel.z),
            runs,
        }
    }
}

/// How far a fielder is drawn toward strokes this many radians from them:
/// a stroke there counts fully, one `PULL_WIDTH` off about a third.
const PULL_WIDTH: f32 = 0.45;
/// The weight of where they were set to begin with, against the strokes.
const PRIOR: f32 = 1.5;
/// The most a fielder is moved round, in radians, from where they began.
const MOST_ROUND: f32 = 0.5;
/// Boundaries near a fielder in the ring send them back: this many
/// strokes' worth puts them halfway to the rope.
const BACK_HALF: f32 = 4.0;
/// How much each stroke before the last still counts.
const MEMORY: f32 = 0.8;
/// Metres a fielder moves between two balls of an over, at most.
const STEP: f32 = 7.0;

/// The field for `bowler` to a `hand`ed batter in the powerplay, in the
/// world.
pub fn placings(bowler: Bowler, hand: Hand) -> [Fielder; 11] {
    set(bowler, hand, true, &[], None)
}

/// The field for `bowler` to a `hand`ed batter who has scored `wagon`,
/// oldest first, in the world: in the `powerplay`, the first overs, two
/// slips, and after it one and a fielder in the deep. The ring and the deep move round toward
/// where the runs went, and back when they went for four; from `was`, the
/// field for the ball before by the same bowler, a step at a time.
pub fn set(
    bowler: Bowler,
    hand: Hand,
    powerplay: bool,
    wagon: &[Scored],
    was: Option<&[Fielder; 11]>,
) -> [Fielder; 11] {
    let mut base = match bowler {
        Bowler::Pace => PACE_FIELD,
        Bowler::Spin => SPIN_FIELD,
    };
    if bowler == Bowler::Pace && !powerplay {
        base[2] = DEEP_COVER;
    }
    let mirror = |p: Vec2| Vec2::new(p.x * hand.side(), p.y);
    let weights: Vec<(f32, f32, bool)> = wagon
        .iter()
        .rev()
        .enumerate()
        .map(|(age, s)| {
            let w = (0.4 + f32::from(s.runs)) * MEMORY.powi(age as i32);
            (s.angle, w, s.runs >= 4)
        })
        .collect();
    let mut out = base;
    for (k, f) in out.iter_mut().enumerate() {
        if f.role == Role::Field {
            let round = f.at.x.atan2(f.at.y);
            let (mut pull, mut heat, mut fours) = (0.0, 0.0, 0.0);
            for &(angle, w, four) in &weights {
                let d = wrap(angle - round);
                let near = w * (-(d / PULL_WIDTH).powi(2)).exp();
                pull += near * d;
                heat += near;
                if four {
                    fours += near;
                }
            }
            let turn = (pull / (PRIOR + heat)).clamp(-MOST_ROUND, MOST_ROUND);
            let angle = round + turn;
            let out_to = rope_along(angle) - 6.0;
            let depth = f.at.length();
            let depth = depth + (out_to - depth).max(0.0) * fours / (fours + BACK_HALF);
            f.at = Vec2::new(angle.sin(), angle.cos()) * depth;
        }
        let at = mirror(f.at);
        let from = was.map_or(at, |w| w[k].at);
        f.from = from;
        f.at = from + (at - from).clamp_length_max(STEP);
    }
    out
}

/// `a` turned into -π..π.
fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// How far the rope is from the striker, `angle` from straight.
fn rope_along(angle: f32) -> f32 {
    let u = Vec2::new(angle.sin(), angle.cos());
    let along = u.dot(ground::CENTRE);
    along + (along * along - ground::CENTRE.length_squared() + ROPE * ROPE).sqrt()
}

/// How good the fielding side is, as a share of the best: how fast they
/// get to the ball, and how often they hold a catch.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Skill {
    pub pace: f32,
    pub hands: f32,
}

impl Skill {
    pub const BEST: Skill = Skill {
        pace: 1.0,
        hands: 1.0,
    };
}

/// How fast a fielder gets going from set, metres a second each second.
const ACCEL: f32 = 5.0;

/// Seconds to run `far` metres from set, up to `top` metres a second.
fn run_time(far: f32, top: f32) -> f32 {
    let speeding = top * top / (2.0 * ACCEL);
    if far < speeding {
        (2.0 * far / ACCEL).sqrt()
    } else {
        top / ACCEL + (far - speeding) / top
    }
}

/// How a fielder moves.
fn moves(f: &Fielder) -> (f32, f32, f32) {
    // Reaction, metres per second, and how far a dive or a stretch reaches.
    match f.role {
        Role::Keeper => (0.12, 4.0, 0.9),
        // Still in the follow-through.
        Role::Bowler => (0.45, 6.0, 1.2),
        _ => (0.3, 7.5, 1.5),
    }
}

/// Catches below this, about the shins, are out of reach: the ball is
/// on its way into the turf.
const LOWEST: f32 = 0.3;

/// Catches above this are out of reach.
fn highest(f: &Fielder) -> f32 {
    if f.keeper() { 2.2 } else { 2.7 }
}

/// A fielder running to where they meet the ball.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Chase {
    pub by: usize,
    pub from: Vec3,
    pub to: Vec3,
    pub start: f32,
    pub arrive: f32,
}

/// What became of a ball off the bat.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Fate {
    Caught {
        by: usize,
        at: f32,
    },
    Boundary {
        six: bool,
        at: f32,
    },
    /// Stopped by a fielder at `at`; the batters ran `runs` meanwhile.
    Fielded {
        by: usize,
        at: f32,
        runs: u8,
    },
}

/// Seconds per run, and the start the batters have: the non-striker is
/// backing up as the ball is hit.
const RUN: f32 = 3.0;
/// The first run, from a standing start, takes this long.
const FIRST_RUN: f32 = 3.6;
const START: f32 = 0.2;
/// Metres a second the throw comes in at, and the seconds to gather it,
/// throw, and break the wicket.
const THROW: f32 = 28.0;
const GATHER: f32 = 0.5;
const GATHER_PER_METRE: f32 = 0.06;
const GATHER_MOST: f32 = 1.4;

/// The fate of the ball flying `flight` off the bat at `hit`, and who
/// went after it. `dropped` hears of each chance put down.
pub fn field(
    flight: &Flight,
    hit: f32,
    fielders: &[Fielder],
    skill: Skill,
    rng: &mut Rng,
    mut dropped: impl FnMut(usize),
) -> (Fate, Option<Chase>) {
    let mut tried = vec![false; fielders.len()];
    let need = |f: &Fielder, p: Vec3, reach: f32| {
        let (react, speed, _) = moves(f);
        let far = (Vec2::new(p.x, p.z).distance(f.at) - reach).max(0.0);
        react + run_time(far, speed * skill.pace)
    };
    let chase = |by: usize, to: Vec3, arrive: f32| {
        let f = &fielders[by];
        Some(Chase {
            by,
            from: Vec3::new(f.at.x, 0.0, f.at.y),
            to: Vec3::new(to.x, 0.0, to.z),
            start: hit + moves(f).0,
            arrive,
        })
    };
    // Whoever comes nearest to cutting it off, and where, should it beat
    // them all: they run for it anyway.
    let mut nearest: Option<(f32, usize, Vec3)> = None;
    let first = ((hit - flight.start) / crate::ball::DT).ceil() as usize;
    for i in first..flight.samples.len() {
        let t = flight.time(i);
        let p = flight.samples[i];
        let since = t - hit;
        let landed = flight.first_bounce(hit).is_some_and(|(b, _)| b <= t);
        if ground::from_centre(p) > ROPE {
            return (
                Fate::Boundary {
                    six: !landed,
                    at: t,
                },
                nearest.and_then(|(_, k, p)| chase(k, p, hit + need(&fielders[k], p, 0.8))),
            );
        }
        for (k, f) in fielders.iter().enumerate() {
            let late = need(f, p, 0.8) - since;
            if nearest.is_none_or(|(l, ..)| late < l) {
                nearest = Some((late, k, p));
            }
        }
        if !landed {
            for (k, f) in fielders.iter().enumerate() {
                let (_, _, reach) = moves(f);
                if tried[k] || p.y > highest(f) || p.y < LOWEST || need(f, p, reach) > since {
                    continue;
                }
                tried[k] = true;
                let d = Vec2::new(p.x, p.z).distance(f.at);
                let speed = flight.vel(t).length();
                let sure = if d < 0.7 { 0.96 } else { 0.78 } - if speed > 30.0 { 0.2 } else { 0.0 };
                // Off balance in the follow-through, the bowler seldom holds one.
                let sure = if f.role == Role::Bowler {
                    sure * 0.4
                } else {
                    sure
                };
                if rng.chance(sure * skill.hands) {
                    return (Fate::Caught { by: k, at: t }, chase(k, p, t));
                }
                dropped(k);
            }
        } else if p.y < 1.0 {
            let stop = fielders
                .iter()
                .enumerate()
                .filter(|(_, f)| need(f, p, 0.8) <= since)
                .min_by(|a, b| need(a.1, p, 0.8).total_cmp(&need(b.1, p, 0.8)));
            if let Some((k, _)) = stop {
                let moved = Vec2::new(p.x, p.z).distance(fielders[k].at);
                return (fielded(k, p, since, t, moved), chase(k, p, t));
            }
        }
    }
    // It stopped where no one had yet reached: the nearest gets to it.
    let p = *flight
        .samples
        .last()
        .expect("a flight has its first sample");
    let end = flight.end();
    let (k, t) = fielders
        .iter()
        .enumerate()
        .map(|(k, f)| (k, (hit + need(f, p, 0.8)).max(end)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("there are fielders");
    let moved = Vec2::new(p.x, p.z).distance(fielders[k].at);
    (fielded(k, p, t - hit, t, moved), chase(k, p, t))
}

/// The ball picked up at `p`, `since` seconds after it was hit, by a
/// fielder who `moved` metres to it: how many the batters ran before the
/// throw came in. One straight at a fielder is taken cleanly and thrown
/// at once; one they ran or dived for, less so.
fn fielded(by: usize, p: Vec3, since: f32, at: f32, moved: f32) -> Fate {
    let to_stumps = Vec2::new(p.x, p.z)
        .distance(Vec2::ZERO)
        .min(Vec2::new(p.x, p.z).distance(Vec2::new(0.0, PITCH)));
    let gather = (GATHER + GATHER_PER_METRE * moved).min(GATHER_MOST);
    let total = since + gather + to_stumps / THROW;
    Fate::Fielded {
        by,
        at,
        runs: if total + START < FIRST_RUN {
            0
        } else {
            (1.0 + ((total + START - FIRST_RUN) / RUN).floor()).min(3.0) as u8
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ball::Ball;

    fn off_the_bat(vel: Vec3) -> Flight {
        let ball = Ball {
            bounces: 1,
            ..Ball::new(Vec3::new(0.0, 0.8, 1.9), vel)
        };
        Flight::fly(ball, 1.0, 15.0, |_, b| {
            ground::from_centre(b.pos) > ROPE + 2.0
        })
    }

    #[test]
    fn over_the_rope_on_the_full_is_six_and_along_the_ground_four() {
        let mut rng = Rng::new(1);
        let high = off_the_bat(Vec3::new(0.0, 22.0, 30.0));
        assert!(matches!(
            field(&high, 1.0, &[], Skill::BEST, &mut rng, |_| {}).0,
            Fate::Boundary { six: true, .. }
        ));
        let low = off_the_bat(Vec3::new(0.0, 1.0, 34.0));
        assert!(matches!(
            field(&low, 1.0, &[], Skill::BEST, &mut rng, |_| {}).0,
            Fate::Boundary { six: false, .. }
        ));
    }

    #[test]
    fn someone_runs_after_a_boundary_they_cannot_stop() {
        let field_ = placings(Bowler::Pace, Hand::Right);
        for vel in [
            Vec3::new(0.0, 1.0, 34.0),
            Vec3::new(-24.0, 1.0, 24.0),
            Vec3::new(10.0, 22.0, 28.0),
        ] {
            let flight = off_the_bat(vel);
            let (fate, chase) = field(&flight, 1.0, &field_, Skill::BEST, &mut Rng::new(1), |_| {});
            assert!(matches!(fate, Fate::Boundary { .. }), "{vel}: {fate:?}");
            let c = chase.expect("someone chases a boundary");
            // Toward the ball's line, nearer it than where they stood.
            let way = Vec2::new(vel.x, vel.z).normalize();
            let line = |p: Vec3| {
                let p = Vec2::new(p.x, p.z);
                (p - way * p.dot(way)).length()
            };
            assert!(
                line(c.to) < line(c.from),
                "{vel}: {} ran {} to {}",
                field_[c.by].name,
                c.from,
                c.to
            );
            assert!(c.arrive > c.start, "{c:?}");
        }
    }

    #[test]
    fn an_edge_to_the_keeper_is_usually_caught() {
        let field_ = placings(Bowler::Pace, Hand::Right);
        let caught = (0..40)
            .filter(|&seed| {
                let edge = off_the_bat(Vec3::new(-0.3, 3.0, -24.0));
                matches!(
                    field(
                        &edge,
                        1.0,
                        &field_,
                        Skill::BEST,
                        &mut Rng::new(seed),
                        |_| {}
                    )
                    .0,
                    Fate::Caught { by: 0 | 1, .. }
                )
            })
            .count();
        assert!(caught > 28, "{caught} of 40");
    }

    #[test]
    fn a_push_into_the_ring_is_a_single_at_most_and_the_deep_gives_more() {
        let field_ = placings(Bowler::Pace, Hand::Right);
        let runs = |vel: Vec3| match field(
            &off_the_bat(vel),
            1.0,
            &field_,
            Skill::BEST,
            &mut Rng::new(1),
            |_| {},
        )
        .0
        {
            Fate::Fielded { runs, .. } => runs,
            other => panic!("{other:?}"),
        };
        assert!(runs(Vec3::new(-2.0, -0.5, 3.0)) <= 1);
        // Straight at mid-off, hard: a quick single at most.
        assert!(runs(Vec3::new(-11.0, 0.0, 24.0)) <= 1);
        // Into the gap between midwicket and mid-on: they run.
        assert!(runs(Vec3::new(13.0, 0.0, 20.0)) >= 1);
    }

    #[test]
    fn the_field_moves_round_to_where_the_runs_go_a_step_at_a_time() {
        // Every run through midwicket, toward the leg side.
        let wagon = vec![
            Scored {
                angle: 0.75,
                runs: 2
            };
            6
        ];
        let base = placings(Bowler::Pace, Hand::Right);
        let set_ = set(Bowler::Pace, Hand::Right, true, &wagon, None);
        let angle = |f: &Fielder| f.at.x.atan2(f.at.y);
        // Mid-on and midwicket close in on the gap; the slips stay.
        assert!(angle(&set_[6]) > angle(&base[6]) + 0.2, "mid-on");
        assert!(angle(&set_[7]) < angle(&base[7]) - 0.1, "midwicket");
        assert_eq!(set_[1].at, base[1].at);
        // From the last ball's field, no one moves more than a step.
        let next = set(Bowler::Pace, Hand::Right, true, &wagon, Some(&base));
        for (f, was) in next.iter().zip(&base) {
            assert_eq!(f.from, was.at);
            assert!(f.at.distance(was.at) <= STEP + 1e-3, "{}", f.name);
        }
        // A left-hander's field is the mirror.
        let left = set(Bowler::Pace, Hand::Left, true, &wagon, None);
        assert!((left[6].at.x + set_[6].at.x).abs() < 1e-4);
    }

    #[test]
    fn fours_send_the_ring_back() {
        let base = placings(Bowler::Pace, Hand::Right);
        let fours = vec![
            Scored {
                angle: -0.85,
                runs: 4
            };
            6
        ];
        let set_ = set(Bowler::Pace, Hand::Right, true, &fours, None);
        // Cover goes back toward the rope.
        assert!(set_[4].at.length() > base[4].at.length() + 8.0);
    }
}
