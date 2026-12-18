//! Pull back and let go: the finger or the mouse goes down, draws the bat
//! back, and the stroke is played as it lets go. The ball goes the other
//! way from the pull, as from a slingshot.

use game::difficulty::Difficulty;
use game::shot::Key;

/// The shortest pull down the screen that plays a stroke, in CSS pixels.
const LEAST: f32 = 30.0;
/// The pull that lifts the bat all the way.
const FULL: f32 = 90.0;
/// A pull within this of straight down, in radians, hits straight.
const STRAIGHT: f32 = 0.35;

/// Where the press began and where it has got to, in CSS pixels, y down.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Pull {
    pub from: [f32; 2],
    pub at: [f32; 2],
}

impl Pull {
    pub fn new(from: [f32; 2]) -> Pull {
        Pull { from, at: from }
    }

    fn down(&self) -> f32 {
        self.at[1] - self.from[1]
    }

    /// How far the bat is drawn back: 0 on the ground to 1 ready to strike.
    pub fn lift(&self) -> f32 {
        (self.down() / FULL).clamp(0.0, 1.0)
    }

    /// The way letting go now would hit at `level`, if it would.
    pub fn key(&self, level: Difficulty) -> Option<Key> {
        if self.down() < LEAST {
            return None;
        }
        if level == Difficulty::Easy {
            return Some(Key::Any);
        }
        let across = (self.at[0] - self.from[0]).atan2(self.down());
        Some(if across.abs() <= STRAIGHT {
            Key::Straight
        } else if across < 0.0 {
            Key::Right
        } else {
            Key::Left
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pulled(x: f32, y: f32) -> Pull {
        Pull {
            from: [200.0, 300.0],
            at: [200.0 + x, 300.0 + y],
        }
    }

    #[test]
    fn a_touch_that_is_not_pulled_down_plays_nothing() {
        for level in Difficulty::ALL {
            for (x, y) in [(0.0, 0.0), (0.0, 20.0), (0.0, -120.0), (150.0, 5.0)] {
                assert_eq!(pulled(x, y).key(level), None, "{level:?} {x} {y}");
            }
        }
    }

    #[test]
    fn the_ball_goes_the_other_way_from_the_pull() {
        for (x, key) in [
            (-60.0, Key::Right),
            (-10.0, Key::Straight),
            (0.0, Key::Straight),
            (10.0, Key::Straight),
            (60.0, Key::Left),
        ] {
            let p = pulled(x, 80.0);
            assert_eq!(p.key(Difficulty::Easy), Some(Key::Any));
            assert_eq!(p.key(Difficulty::Medium), Some(key), "{x}");
            assert_eq!(p.key(Difficulty::Hard), Some(key), "{x}");
        }
    }

    #[test]
    fn the_bat_rises_with_the_pull_and_no_further_than_ready() {
        assert_eq!(pulled(0.0, -50.0).lift(), 0.0);
        assert_eq!(pulled(0.0, 45.0).lift(), 0.5);
        assert_eq!(pulled(0.0, 400.0).lift(), 1.0);
    }
}
