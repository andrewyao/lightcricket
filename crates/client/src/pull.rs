//! Pull back and let go: the finger or the mouse goes down, draws the bat
//! back, and the stroke is played as it lets go. The ball goes the other
//! way from the pull, as from a slingshot.

use game::shot::Key;

use crate::push::LONG;

/// The shortest pull down the screen that plays a stroke, in CSS pixels.
const LEAST: f32 = 30.0;
/// The pull that lifts the bat all the way.
const FULL: f32 = 90.0;
/// How far up the shortest pull that plays a stroke lifts the bat.
pub const ARMED: f32 = LEAST / FULL;
/// The shortest pull that aims the bat.
const TURNS: f32 = 8.0;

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

    /// The way the bat is aimed, away from the pull, in radians to the right
    /// of straight up.
    pub fn facing(&self) -> f32 {
        if self.down() < TURNS {
            return 0.0;
        }
        (self.from[0] - self.at[0]).atan2(self.down())
    }

    /// How far it has been pulled.
    pub fn far(&self) -> f32 {
        (self.at[0] - self.from[0]).hypot(self.down())
    }

    /// The way letting go now would hit, if it would.
    pub fn key(&self) -> Option<Key> {
        (self.down() >= LEAST).then(|| Key::Toward {
            left: -self.facing().to_degrees().round() as i16,
            long: self.far() >= LONG,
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
        for (x, y) in [(0.0, 0.0), (0.0, 20.0), (0.0, -120.0), (150.0, 5.0)] {
            assert_eq!(pulled(x, y).key(), None, "{x} {y}");
        }
    }

    #[test]
    fn the_ball_goes_the_other_way_from_the_pull() {
        for (x, left) in [
            (-80.0_f32, -45),
            (-10.0, -7),
            (0.0, 0),
            (10.0, 7),
            (80.0, 45),
        ] {
            let long = x.abs() == 80.0;
            let key = Key::Toward { left, long };
            assert_eq!(pulled(x, 80.0).key(), Some(key), "{x}");
        }
    }

    #[test]
    fn the_bat_rises_with_the_pull_and_no_further_than_ready() {
        assert_eq!(pulled(0.0, -50.0).lift(), 0.0);
        assert_eq!(pulled(0.0, 45.0).lift(), 0.5);
        assert_eq!(pulled(0.0, 400.0).lift(), 1.0);
    }
}
