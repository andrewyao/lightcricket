//! The kinds of batter a side can send in, and how each bats.

use crate::difficulty::{Difficulty, Tolerance};
use crate::stance::Hand;

/// How a batter is built. It changes how they look, and nothing they do.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Build {
    #[default]
    Man,
    Woman,
}

/// Someone in the batting order.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Guard {
    pub hand: Hand,
    pub batter: Batter,
    pub build: Build,
}

/// Who bats. Sent in when a batter is out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Batter {
    /// Bats just as the level has it.
    #[default]
    AllRounder,
    /// Hard to get out, and slow to score.
    Anchor,
    /// Hits it hard, with less room to.
    Hitter,
}

impl Batter {
    pub const ALL: [Batter; 3] = [Batter::AllRounder, Batter::Anchor, Batter::Hitter];

    pub fn name(self) -> &'static str {
        match self {
            Batter::AllRounder => "All-rounder",
            Batter::Anchor => "Anchor",
            Batter::Hitter => "Power hitter",
        }
    }

    /// What they are like, for whoever picks them.
    pub fn about(self) -> &'static str {
        match self {
            Batter::AllRounder => "A bit of both",
            Batter::Anchor => "Easy to time, keeps it down",
            Batter::Hitter => "More power, harder to time",
        }
    }

    /// The room they get at `level`. Set with `examples/batters.rs`, for each to
    /// win a short chase about as often. A long one wants the hitter's runs.
    pub fn tolerance(self, level: Difficulty) -> Tolerance {
        let usual = level.tolerance();
        let with = |room: f32, chance: f32, power: f32, loft: f32| Tolerance {
            window: usual.window * room,
            reach: usual.reach * room,
            sweet: usual.sweet * room,
            misread: usual.misread * chance,
            beaten: usual.beaten * chance,
            power,
            loft,
            ..usual
        };
        match self {
            Batter::AllRounder => usual,
            Batter::Anchor => with(1.25, 0.6, 0.92, 0.5),
            Batter::Hitter => with(0.6, 1.5, 1.15, 1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::innings::Innings;
    use crate::play::Outcome;
    use crate::rand::{Rng, normal};
    use crate::shot::{Key, Manner, Shot, ideal};
    use crate::stance::Stance;

    /// Runs and wickets a hundred balls for `batter`, timed as a good club
    /// player does.
    fn bats(batter: Batter, level: Difficulty) -> (f32, f32) {
        const BALLS: usize = 16000;
        let mut rng = Rng::new(5);
        let stance = Stance::new(Hand::Right);
        let mut innings = Innings::new(level, Hand::Right, 0);
        let (mut runs, mut outs) = (0.0, 0.0);
        for n in 0..BALLS {
            if n % 60 == 0 {
                innings = Innings::new(level, Hand::Right, n as u64);
                for k in 0..innings.order().len() {
                    innings.take_guard(
                        k,
                        Guard {
                            batter,
                            ..Guard::default()
                        },
                    );
                }
            }
            let d = innings.bowl();
            let shot = ideal(&d.flight, &stance).map(|(at, stroke)| Shot {
                how: Manner::FULL,
                key: *Key::ALL
                    .iter()
                    .find(|k| k.strokes(Hand::Right).contains(&stroke))
                    .expect("a key plays it"),
                soft: false,
                pressed: at + normal(&mut rng) * 0.07,
            });
            let p = innings.play_carefully(&d, stance, shot, (0.6, 0.4));
            runs += f32::from(p.outcome.runs());
            outs += f32::from(u8::from(matches!(p.outcome, Outcome::Out(_))));
        }
        let hundred = 100.0 / BALLS as f32;
        (runs * hundred, outs * hundred)
    }

    #[test]
    fn an_anchor_lasts_longer_and_a_hitter_scores_faster() {
        let all = std::thread::scope(|s| {
            Difficulty::ALL
                .map(|level| (level, Batter::ALL.map(|b| s.spawn(move || bats(b, level)))))
                .map(|(level, each)| (level, each.map(|e| e.join().expect("they bat"))))
        });
        for (level, [usual, anchor, hitter]) in all {
            println!("{level:?}: {usual:.1?}, anchor {anchor:.1?}, hitter {hitter:.1?}");
        }
        for (level, [usual, anchor, hitter]) in all {
            assert!(anchor.1 < usual.1 * 0.9, "{level:?}: {anchor:?} {usual:?}");
            assert!(anchor.0 < usual.0, "{level:?}: {anchor:?} {usual:?}");
            assert!(
                hitter.0 > anchor.0 * 1.03,
                "{level:?}: {hitter:?} {anchor:?}"
            );
            assert!(
                hitter.1 > anchor.1 * 1.03,
                "{level:?}: {hitter:?} {anchor:?}"
            );
        }
    }
}
