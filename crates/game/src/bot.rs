//! The computer's batter, for a player who bowls: when it swings, and how well
//! it reads the ball. It bats to win: the faster it needs runs, the harder it
//! hits, the more a change of pace fools it, and the tighter the runs it takes.

use std::collections::VecDeque;

use glam::Vec2;

use crate::batter::{Batter, Guard};
use crate::delivery::{Delivery, Grip};
use crate::difficulty::Difficulty;
use crate::innings::Innings;
use crate::play::Played;
use crate::rand::{Rng, normal};
use crate::shot::{self, Key, Manner, Shot};
use crate::stance::Stance;

/// The balls it remembers.
const REMEMBERS: usize = 6;
/// A ball that lands this near another is much the same one, in metres across
/// and along.
const ALIKE: Vec2 = Vec2::new(0.25, 1.0);

/// How often it is waiting for a ball it wholly foresaw, and meets it to the
/// moment.
const NAILED: f32 = 0.3;

/// What a level of batter does with the ball it sees.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Skill {
    /// How far off the moment it swings, in seconds, as a standard deviation,
    /// at a ball unlike the last few.
    jitter: f32,
    /// The share of a change of pace it is fooled by.
    fooled: f32,
    /// The balls it only keeps out, as a share.
    blocks: f32,
    /// The runs a ball it makes without taking a risk.
    pace: f32,
}

fn skill(level: Difficulty) -> Skill {
    // By the level it bats at: a hard one to bat at has a poor batter.
    match level {
        Difficulty::Hard => Skill {
            jitter: 0.075,
            fooled: 0.6,
            blocks: 0.12,
            pace: 1.4,
        },
        Difficulty::Medium => Skill {
            jitter: 0.085,
            fooled: 0.45,
            blocks: 0.1,
            pace: 1.7,
        },
        Difficulty::Easy => Skill {
            jitter: 0.095,
            fooled: 0.35,
            blocks: 0.08,
            pace: 2.0,
        },
    }
}

/// What it needs a ball, as a share of its own pace, before it takes a risk,
/// and what has it risk everything.
const EASY_ENOUGH: f32 = 0.85;
const DESPERATE: f32 = 1.8;
/// With nothing to chase, the most it dares, as the balls run out.
const SETTING: f32 = 0.5;

/// How much it risks on the next ball of `innings`, 0 to 1.
fn dares(innings: &Innings) -> f32 {
    let left = innings.balls_left();
    let Some(needed) = innings.needed() else {
        let gone = f32::from(innings.balls) / f32::from(innings.format.balls());
        return SETTING * gone;
    };
    // Nothing is kept for after the last ball.
    if left <= 1 && needed > 1 {
        return 1.0;
    }
    let rate = f32::from(needed) / f32::from(left.max(1));
    let asked = rate / skill(innings.difficulty).pace;
    ((asked - EASY_ENOUGH) / (DESPERATE - EASY_ENOUGH)).clamp(0.0, 1.0)
}

/// Seconds to spare that it wants on a close run, and what it does without
/// when it risks everything.
const TO_SPARE: f32 = 0.4;
const CHANCES_IT: f32 = 0.55;
/// The more of a change of pace it is fooled by as it swings for the rope.
const SWUNG_THROUGH: f32 = 1.2;
/// And the worse it times one, as a share.
const WILDER: f32 = 1.45;

/// The batter, and the last few balls it faced.
#[derive(Clone, Debug)]
pub struct Bot {
    seen: VecDeque<(&'static Grip, Vec2)>,
    rng: Rng,
}

impl Bot {
    pub fn new(seed: u64) -> Bot {
        Bot {
            seen: VecDeque::new(),
            rng: Rng::new(seed ^ 0xb07),
        }
    }

    /// Bats against `delivery` for `innings`, runs and all.
    pub fn bat(
        &mut self,
        innings: &mut Innings,
        delivery: &Delivery,
        stance: Stance,
    ) -> (Option<Shot>, Played) {
        let dare = dares(innings);
        let big = self.rng.chance(dare);
        let shot = self.shot(delivery, &stance, innings.difficulty, big);
        let react = (0.6 + normal(&mut self.rng) * 0.15).max(0.3);
        let margin = TO_SPARE - CHANCES_IT * dare + normal(&mut self.rng) * 0.35;
        let place = innings.crease().facing;
        let usual = innings.guard(place);
        if big {
            let batter = Batter::Hitter;
            innings.take_guard(place, Guard { batter, ..usual });
        }
        let played = innings.play_carefully(delivery, stance, shot, (react, margin));
        innings.take_guard(place, usual);
        (shot, played)
    }

    fn shot(
        &mut self,
        d: &Delivery,
        stance: &Stance,
        level: Difficulty,
        big: bool,
    ) -> Option<Shot> {
        let skill = skill(level);
        let (expected, foreseen) = self.reads(d);
        // Drawn every time, so that one ball does not change the luck of the next.
        let off = normal(&mut self.rng) * skill.jitter * (1.3 - 0.75 * foreseen);
        let soft = self.rng.chance(skill.blocks);
        let waiting = self.rng.chance(NAILED * foreseen);
        let (at, _) = shot::ideal(&d.flight, stance)?;
        // It swings for the pace it expects: early at a slower ball.
        let late = d.flight.crossing(1.0, 0.0)? * (expected - 1.0);
        let fooled = skill.fooled * if big { 1.0 + SWUNG_THROUGH } else { 1.0 };
        let off = off * if big { WILDER } else { 1.0 };
        let guess = off - late * fooled * (1.0 - foreseen);
        Some(Shot {
            key: Key::Any,
            soft: soft && !waiting && !big,
            how: Manner::FULL,
            pressed: at + if waiting { 0.0 } else { guess },
        })
    }

    /// How much slower than it looks for the ball is, as a share of the time
    /// that takes, and how well it knew what was coming, 0 to 1.
    fn reads(&mut self, d: &Delivery) -> (f32, f32) {
        let Some(grip) = d.grip else {
            return (1.0, 0.5);
        };
        let at = d
            .flight
            .first_bounce(0.0)
            .map_or(Vec2::ZERO, |(_, p)| Vec2::new(p.x, p.z));
        let n = self.seen.len().max(1) as f32;
        let pace = self.seen.iter().map(|(g, _)| g.pace).sum::<f32>() / n;
        let expected = if self.seen.is_empty() {
            1.0
        } else {
            pace / grip.pace
        };
        let same = self
            .seen
            .iter()
            .filter(|(g, _)| g.name == grip.name)
            .count();
        let near = |p: &Vec2| ((*p - at) / ALIKE).length() < 1.0;
        let alike = self.seen.iter().filter(|(_, p)| near(p)).count();
        let share = |k: usize| k as f32 / REMEMBERS as f32;
        if self.seen.len() == REMEMBERS {
            self.seen.pop_front();
        }
        self.seen.push_back((grip, at));
        (expected, 0.4 * share(same) + 0.6 * share(alike))
    }

    /// A new bowler: nothing seen of them yet.
    pub fn forget(&mut self) {
        self.seen.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::{ATTACK, Release, Style};
    use crate::innings::{Format, Status};
    use crate::play::Outcome;
    use crate::stance::Hand;
    use crate::umpire::Dismissal;

    const SHORT: Format = Format {
        overs: 2,
        running: true,
    };

    /// What a computer's side does in many innings, chasing `target`, off one
    /// grip of `style` or all of them in turn.
    struct Tally {
        balls: f32,
        runs: f32,
        wickets: f32,
        run_outs: f32,
        won: f32,
    }

    fn chase(target: u16, style: &'static Style, mixed: bool) -> Tally {
        let mut t = Tally {
            balls: 0.0,
            runs: 0.0,
            wickets: 0.0,
            run_outs: 0.0,
            won: 0.0,
        };
        let level = Difficulty::Medium;
        for seed in 0..150 {
            let mut i = Innings::defending(SHORT, level, Hand::Right, style, seed);
            i.target = Some(target);
            let mut bot = Bot::new(seed);
            while i.status() == Status::Batting {
                // The slower ball now and then, when they are not expecting it.
                let slower = mixed && i.log.len() % 3 == 2;
                let release = Release {
                    spot: Vec2::new(-0.2, 5.5),
                    grip: &style.grips[if slower { style.grips.len() - 1 } else { 0 }],
                    action: Default::default(),
                    late: Some(0.0),
                };
                let d = i.release(release, level.release_window());
                let (_, p) = bot.bat(&mut i, &d, Stance::new(Hand::Right));
                t.balls += 1.0;
                t.runs += f32::from(p.outcome.runs());
                if let Outcome::Out(how) = p.outcome {
                    t.wickets += 1.0;
                    t.run_outs += f32::from(u8::from(matches!(how, Dismissal::RunOut { .. })));
                }
            }
            assert!(i.order().iter().all(|g| g.batter == Batter::AllRounder));
            t.won += f32::from(u8::from(i.status() == Status::Won));
        }
        t
    }

    #[test]
    fn it_risks_more_the_faster_it_needs_runs() {
        let mut i = Innings::defending(SHORT, Difficulty::Medium, Hand::Right, &ATTACK[0], 1);
        let mut at = |target: u16, balls: u8| {
            (i.target, i.balls) = (Some(target), balls);
            dares(&i)
        };
        assert_eq!(at(8, 0), 0.0, "in hand");
        assert!(at(24, 0) > at(20, 0) && at(20, 6) > at(20, 0));
        assert_eq!(at(40, 0), 1.0);
        assert_eq!(at(2, 11), 1.0, "two off the last ball");
    }

    #[test]
    fn chasing_a_lot_it_scores_faster_and_gets_out_more() {
        let few = chase(10, &ATTACK[0], false);
        let many = chase(40, &ATTACK[0], false);
        assert!(many.runs / many.balls > few.runs / few.balls);
        assert!(many.wickets / many.balls > 1.3 * few.wickets / few.balls);
        assert!(many.run_outs / many.balls > few.run_outs / few.balls);
        assert!(many.won < few.won);
    }

    #[test]
    fn a_change_of_pace_costs_it_more_when_it_is_swinging_hard() {
        let costs = |target| {
            let [same, mixed] = [false, true].map(|m| chase(target, &ATTACK[0], m));
            same.runs / same.balls - mixed.runs / mixed.balls
                + (mixed.wickets / mixed.balls - same.wickets / same.balls)
        };
        let (calm, hard) = (costs(8), costs(40));
        assert!(hard > 0.1 && hard > calm, "{calm} {hard}");
    }
}
