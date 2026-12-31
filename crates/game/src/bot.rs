//! The computer's batter, for a player who bowls: when it swings, and how well
//! it reads the ball.

use std::collections::VecDeque;

use glam::Vec2;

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
}

fn skill(level: Difficulty) -> Skill {
    // By the level it bats at: a hard one to bat at has a poor batter.
    match level {
        Difficulty::Hard => Skill {
            jitter: 0.075,
            fooled: 0.6,
            blocks: 0.12,
        },
        Difficulty::Medium => Skill {
            jitter: 0.085,
            fooled: 0.45,
            blocks: 0.1,
        },
        Difficulty::Easy => Skill {
            jitter: 0.095,
            fooled: 0.35,
            blocks: 0.08,
        },
    }
}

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
        let shot = self.shot(delivery, &stance, innings.difficulty);
        let react = (0.6 + normal(&mut self.rng) * 0.15).max(0.3);
        let margin = 0.4 + normal(&mut self.rng) * 0.35;
        let played = innings.play_carefully(delivery, stance, shot, (react, margin));
        (shot, played)
    }

    fn shot(&mut self, d: &Delivery, stance: &Stance, level: Difficulty) -> Option<Shot> {
        let skill = skill(level);
        let (expected, foreseen) = self.reads(d);
        // Drawn every time, so that one ball does not change the luck of the next.
        let off = normal(&mut self.rng) * skill.jitter * (1.3 - 0.75 * foreseen);
        let soft = self.rng.chance(skill.blocks);
        let waiting = self.rng.chance(NAILED * foreseen);
        let (at, _) = shot::ideal(&d.flight, stance)?;
        // It swings for the pace it expects: early at a slower ball.
        let late = d.flight.crossing(1.0, 0.0)? * (expected - 1.0);
        let guess = off - late * skill.fooled * (1.0 - foreseen);
        Some(Shot {
            key: Key::Any,
            soft: soft && !waiting,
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
