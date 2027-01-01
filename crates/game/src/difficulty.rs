//! How much room the batter gets, and how hard the bowling is, at each
//! level. Every number a level changes lives here.

/// The game's levels.
use crate::fielding::Skill;
use crate::innings::Format;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum Difficulty {
    Easy,
    #[default]
    Medium,
    Hard,
}

/// The room around a stroke: within it the game finds the best contact it
/// allows, then varies it by chance.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Tolerance {
    /// Seconds either side of the moment the keys meant.
    pub window: f32,
    /// Metres the ball may miss the middle of the bat by and still be
    /// middled.
    pub reach: f32,
    /// The spread of chance over the result, as a share of it.
    pub sigma: f32,
    /// Metres the ball moves late, after the batter has committed: the
    /// spread of where the bat goes from where the ball is.
    pub misread: f32,
    /// Seconds either side of the moment inside which the ball is hit
    /// with all the bat has: past it, inside the window, it is pushed.
    pub sweet: f32,
    /// How readily the ball beats the bat.
    pub beaten: f32,
    /// Seconds either side of the moment that count as perfect: on the
    /// right side, a six.
    pub perfect: f32,
    /// How much the manner of a swing counts, from not at all to in full:
    /// see `shot::Manner`.
    pub manner: f32,
    /// How fast the ball comes off the bat of a full swing, against the usual.
    pub power: f32,
    /// How high strokes send it, against the usual.
    pub loft: f32,
}

/// How well a side bowls.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Bowling {
    /// The share of balls that are bad ones, there to be hit.
    pub loose: f32,
    /// How much the ball swings and seams, as a multiple of the usual.
    pub movement: f32,
    /// The share of their real pace the bowlers bowl at.
    pub pace: f32,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    pub fn tolerance(self) -> Tolerance {
        match self {
            Difficulty::Easy => Tolerance {
                window: 0.300,
                reach: 0.30,
                sigma: 0.03,
                misread: 0.014,
                sweet: 0.1,
                beaten: 0.02,
                perfect: 0.014,
                manner: 0.0,
                power: 1.0,
                loft: 1.0,
            },
            Difficulty::Medium => Tolerance {
                window: 0.200,
                reach: 0.20,
                sigma: 0.06,
                misread: 0.022,
                sweet: 0.07,
                beaten: 0.05,
                perfect: 0.008,
                manner: 0.5,
                power: 1.0,
                loft: 1.0,
            },
            Difficulty::Hard => Tolerance {
                window: 0.120,
                reach: 0.12,
                sigma: 0.10,
                misread: 0.024,
                sweet: 0.05,
                beaten: 0.07,
                perfect: 0.004,
                manner: 1.0,
                power: 1.0,
                loft: 1.0,
            },
        }
    }

    /// The runs to chase in `format`. The short chases are set by hand, a
    /// little under what a good club batter makes; the rest are about what
    /// one makes, so the chase is close.
    pub fn target(self, format: Format) -> u16 {
        let short = match (format.overs, self) {
            (2, Difficulty::Easy) => Some(18),
            (2, Difficulty::Medium) => Some(16),
            (2, Difficulty::Hard) => Some(15),
            (5, Difficulty::Easy) => Some(45),
            (5, Difficulty::Medium) => Some(40),
            (5, Difficulty::Hard) => Some(38),
            _ => None,
        };
        if let Some(runs) = short.filter(|_| format.running) {
            return runs;
        }
        // Runs an over with running, and without: boundaries only.
        let (running, boundaries) = match self {
            Difficulty::Easy => (14.1, 10.0),
            Difficulty::Medium => (11.3, 7.2),
            Difficulty::Hard => (8.8, 5.0),
        };
        let per_over = if format.running { running } else { boundaries };
        (per_over * f32::from(format.overs)).round() as u16
    }

    /// How well the other side fields.
    pub fn fielding(self) -> Skill {
        match self {
            Difficulty::Easy => Skill {
                pace: 0.85,
                hands: 0.75,
            },
            Difficulty::Medium => Skill {
                pace: 0.93,
                hands: 0.88,
            },
            Difficulty::Hard => Skill::BEST,
        }
    }

    /// How the computer's side bowls: a little better when `keen`, as it is in
    /// a final.
    pub fn bowling(self, keen: bool) -> Bowling {
        let (loose, movement, pace) = match (self, keen) {
            (Difficulty::Easy, false) => (0.35, 0.4, 0.8),
            (Difficulty::Easy, true) => (0.26, 0.6, 0.84),
            (Difficulty::Medium, false) => (0.2, 0.8, 0.9),
            (Difficulty::Medium, true) => (0.13, 1.0, 0.94),
            (Difficulty::Hard, false) => (0.08, 1.2, 1.0),
            (Difficulty::Hard, true) => (0.04, 1.35, 1.03),
        };
        Bowling {
            loose,
            movement,
            pace,
        }
    }

    /// The level the other side plays at, against a player who bowls.
    pub fn flipped(self) -> Difficulty {
        match self {
            Difficulty::Easy => Difficulty::Hard,
            Difficulty::Medium => Difficulty::Medium,
            Difficulty::Hard => Difficulty::Easy,
        }
    }

    /// Seconds either side of the right moment to let the ball go that count
    /// as on time.
    pub fn release_window(self) -> f32 {
        match self {
            Difficulty::Easy => 0.14,
            Difficulty::Medium => 0.1,
            Difficulty::Hard => 0.07,
        }
    }

    /// What the other side chases in `format` against a player who bowls: set
    /// with `examples/spell.rs`, for one who mixes it up and lets go on time to
    /// win about six games in ten when easy and four or five when hard.
    pub fn defends(self, format: Format) -> u16 {
        let per_over = match self {
            Difficulty::Easy => [10.0, 10.0, 9.9],
            Difficulty::Medium => [11.0, 11.1, 11.0],
            Difficulty::Hard => [12.0, 12.6, 12.2],
        };
        let k = Format::OVERS.iter().position(|&n| n >= format.overs);
        (per_over[k.unwrap_or(2)] * f32::from(format.overs)).round() as u16
    }

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Medium => "Medium",
            Difficulty::Hard => "Hard",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_chases_ask_for_the_runs_chosen_for_them() {
        let targets = |overs| {
            Difficulty::ALL.map(|d| {
                d.target(Format {
                    overs,
                    running: true,
                })
            })
        };
        assert_eq!(targets(2), [18, 16, 15]);
        assert_eq!(targets(5), [45, 40, 38]);
    }

    #[test]
    fn harder_levels_give_less_room_and_more_chance() {
        for pair in Difficulty::ALL.windows(2) {
            let (a, b) = (pair[0].tolerance(), pair[1].tolerance());
            assert!(
                b.window < a.window && b.reach < a.reach && b.sigma > a.sigma,
                "{pair:?}"
            );
            assert!(pair[1].bowling(false).pace > pair[0].bowling(false).pace);
        }
    }
}
