//! Where the batter stands, and which way round.
//!
//! Strokes and field placings are written once for a right-hander, whose
//! off side is -X, and mirrored across the pitch for a left-hander: a
//! right-hander's x times `Hand::side` is the world's.

use glam::Vec3;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum Hand {
    #[default]
    Right,
    Left,
}

impl Hand {
    /// +1 for a right-hander, -1 for a left: multiplies a right-hander's x
    /// into the world's, and back.
    pub fn side(self) -> f32 {
        match self {
            Hand::Right => 1.0,
            Hand::Left => -1.0,
        }
    }

    /// `p`, written for a right-hander, for this batter.
    pub fn mirror(self, p: Vec3) -> Vec3 {
        Vec3::new(p.x * self.side(), p.y, p.z)
    }

    pub fn name(self) -> &'static str {
        match self {
            Hand::Right => "Right-handed",
            Hand::Left => "Left-handed",
        }
    }
}

/// One press of an arrow key moves the stance this far across.
pub const ACROSS_STEP: f32 = 0.1;
pub const ACROSS_MOST: f32 = 0.6;
/// And this far down the pitch or back.
pub const FORWARD_STEP: f32 = 0.25;
pub const FORWARD_RANGE: (f32, f32) = (-0.25, 1.0);

/// How far down the pitch an unmoved stance is from where strokes and poses
/// are written: it brings the feet astride the popping crease.
const AT_THE_CREASE: f32 = 0.22;
/// The batter's feet, a right-hander's, before any nudge and before
/// `AT_THE_CREASE`: beside the line of the stumps on the leg side.
const FEET: Vec3 = Vec3::new(0.24, 0.0, 0.95);
/// The eye above the front shoulder, looking past the handle at contact.
const EYES: Vec3 = Vec3::new(0.32, 1.5, 1.05);

/// The batter's place at the crease.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub struct Stance {
    pub hand: Hand,
    /// The world's x the batter has moved across: + toward the screen left.
    pub across: f32,
    /// How far down the pitch the batter has stepped: + toward the bowler.
    pub forward: f32,
}

impl Stance {
    pub fn new(hand: Hand) -> Stance {
        Stance {
            hand,
            ..Stance::default()
        }
    }

    /// Steps `x` across (+ to the screen left) and `z` down the pitch.
    pub fn nudge(&mut self, x: i32, z: i32) {
        self.stand(
            self.across + x as f32 * ACROSS_STEP,
            self.forward + z as f32 * FORWARD_STEP,
        );
    }

    /// Stands `across` and `forward`, or as near as the crease allows.
    pub fn stand(&mut self, across: f32, forward: f32) {
        let (lo, hi) = FORWARD_RANGE;
        self.across = across.clamp(-ACROSS_MOST, ACROSS_MOST);
        self.forward = forward.clamp(lo, hi);
    }

    /// How far down the pitch this stance carries a stroke's own place.
    pub fn down(&self) -> f32 {
        self.forward + AT_THE_CREASE
    }

    /// `p`, a right-hander's point relative to an unmoved stance, in the
    /// world for this batter where they now stand.
    pub fn place(&self, p: Vec3) -> Vec3 {
        self.hand.mirror(p) + Vec3::new(self.across, 0.0, self.down())
    }

    /// The world's `p` as a right-hander's, relative to an unmoved stance:
    /// `place` undone.
    pub fn local(&self, p: Vec3) -> Vec3 {
        self.hand
            .mirror(p - Vec3::new(self.across, 0.0, self.down()))
    }

    pub fn feet(&self) -> Vec3 {
        self.place(FEET)
    }

    pub fn eyes(&self) -> Vec3 {
        self.place(EYES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_batter_takes_guard_astride_the_popping_crease() {
        for hand in [Hand::Right, Hand::Left] {
            let z = Stance::new(hand).feet().z;
            assert!((z - crate::ground::POPPING).abs() < 0.1, "{hand:?}: {z}");
        }
    }

    #[test]
    fn a_left_hander_stands_on_the_other_side_and_nudges_stay_in_range() {
        let r = Stance::new(Hand::Right);
        let l = Stance::new(Hand::Left);
        assert!(r.feet().x > 0.0 && l.feet().x < 0.0);
        let mut s = r;
        for _ in 0..20 {
            s.nudge(1, 1);
        }
        assert_eq!((s.across, s.forward), (ACROSS_MOST, FORWARD_RANGE.1));
        let p = Vec3::new(0.3, 1.0, 2.0);
        assert!(l.local(l.place(p)).abs_diff_eq(p, 1e-6));
    }
}
