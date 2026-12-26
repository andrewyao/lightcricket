//! Where a phone's caption goes: the bottom corner with nothing of the
//! batter, the bat, the stumps or the ball under it.

use glam::{Vec2, Vec3};
use lightrender::View;
use lightrender::figure::{self, Figure, Joint};

/// A round patch in the world that the caption keeps off.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Patch {
    pub at: Vec3,
    pub radius: f32,
}

/// Patches of `radius` in a row from `a` to `b`, with no gaps between.
pub fn row(a: Vec3, b: Vec3, radius: f32) -> impl Iterator<Item = Patch> {
    let n = (a.distance(b) / radius).ceil().max(1.0) as usize;
    (0..=n).map(move |i| Patch {
        at: a.lerp(b, i as f32 / n as f32),
        radius,
    })
}

/// The whole of a batter: their body, with its pads, gloves and helmet.
pub fn body(f: &Figure) -> Vec<Patch> {
    let at = |j| figure::joint(f, j).map(|a| Vec3::from(a.translation));
    let (Some(hips), Some(chest), Some(head)) =
        (at(Joint::Hips), at(Joint::Chest), at(Joint::Head))
    else {
        return Vec::new();
    };
    let mut out = vec![Patch {
        at: head + Vec3::Y * 0.1,
        radius: 0.24,
    }];
    out.extend(row(hips, chest, 0.24).chain(row(chest, head, 0.2)));
    for [shoulder, elbow, hand, knee, foot] in [
        [
            Joint::LeftShoulder,
            Joint::LeftElbow,
            Joint::LeftHand,
            Joint::LeftKnee,
            Joint::LeftFoot,
        ],
        [
            Joint::RightShoulder,
            Joint::RightElbow,
            Joint::RightHand,
            Joint::RightKnee,
            Joint::RightFoot,
        ],
    ] {
        if let (Some(shoulder), Some(elbow), Some(hand)) = (at(shoulder), at(elbow), at(hand)) {
            out.extend(row(shoulder, elbow, 0.13).chain(row(elbow, hand, 0.13)));
        }
        if let (Some(knee), Some(foot)) = (at(knee), at(foot)) {
            out.extend(row(hips, knee, 0.18).chain(row(knee, foot, 0.17)));
            // Out to the toes, whichever way they point.
            out.push(Patch {
                at: foot,
                radius: 0.26,
            });
        }
    }
    out
}

/// A box on the screen, in the units of its size.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Area {
    pub from: Vec2,
    pub to: Vec2,
}

/// How near a patch may come to the caption, in points.
const NEAR: f32 = 4.0;

impl Area {
    /// The same box in the other bottom corner of a screen `wide` across.
    pub fn across(self, wide: f32) -> Area {
        Area {
            from: Vec2::new(wide - self.to.x, self.from.y),
            to: Vec2::new(wide - self.from.x, self.to.y),
        }
    }

    /// Whether any of `patches` is seen under it, from `view` on a screen of
    /// `size`.
    pub fn covers(self, patches: &[Patch], view: &View, size: Vec2) -> bool {
        patches.iter().any(|p| {
            let seen = view.view.transform_point3(p.at);
            let away = -seen.z;
            if away <= 0.0 {
                return false;
            }
            let scale = Vec2::new(view.proj.x_axis.x, view.proj.y_axis.y) * size / 2.0 / away;
            let on = size / 2.0 + Vec2::new(seen.x, -seen.y) * scale;
            on.distance(on.clamp(self.from, self.to)) < p.radius * scale.y + NEAR
        })
    }
}

/// How long the caption stays away once both corners have been taken, so that
/// it does not flicker.
const AWAY: f64 = 0.3;

/// Which corner the caption is in.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub right: bool,
    /// When it may show again.
    back: f64,
}

impl Place {
    /// Moves it only if its corner is `covered`, given for the left and the
    /// right. Returns whether it can show.
    pub fn settle(&mut self, covered: [bool; 2], now: f64) -> bool {
        if covered[usize::from(self.right)] {
            if covered[usize::from(!self.right)] {
                self.back = now + AWAY;
            } else {
                self.right = !self.right;
            }
        }
        now >= self.back
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera;
    use crate::people;
    use crate::swing::{self, Backlift};
    use game::stance::{Hand, Stance};

    /// A phone, and the caption's box in its bottom left corner.
    const PHONE: Vec2 = Vec2::new(390.0, 844.0);
    const LEFT: Area = Area {
        from: Vec2::new(14.0, 749.0),
        to: Vec2::new(132.0, 808.0),
    };

    #[test]
    fn it_takes_the_corner_away_from_the_batter() {
        art::installed();
        let view = camera::from_behind(None, Vec3::ZERO, false, PHONE.x / PHONE.y);
        for hand in [Hand::Right, Hand::Left] {
            let stance = Stance::new(hand);
            let (pose, stood) = swing::play(&stance, None, None, Backlift::Timed, 0.2);
            let batter = body(&people::batter(&stance, &pose, &stood));
            let covered = [LEFT, LEFT.across(PHONE.x)].map(|a| a.covers(&batter, &view, PHONE));
            let mut place = Place {
                right: hand == Hand::Left,
                ..Place::default()
            };
            assert!(place.settle(covered, 1.0), "{hand:?}: {covered:?}");
            assert_eq!(place.right, hand == Hand::Right, "{covered:?}");
        }
    }

    #[test]
    fn it_moves_only_when_it_must_and_hides_with_nowhere_to_go() {
        let mut place = Place::default();
        assert!(place.settle([false, true], 1.0) && !place.right);
        assert!(place.settle([true, false], 1.1) && place.right);
        assert!(place.settle([false, false], 1.2) && place.right);
        assert!(!place.settle([true, true], 1.3));
        assert!(!place.settle([false, false], 1.5));
        assert!(place.settle([false, false], 1.7) && place.right);
    }

    #[test]
    fn what_is_behind_the_camera_is_not_under_it() {
        let view = View::look(Vec3::ZERO, Vec3::Z, PHONE.x / PHONE.y);
        let all = Area {
            from: Vec2::ZERO,
            to: PHONE,
        };
        for (z, seen) in [(5.0, true), (-5.0, false)] {
            let ball = Patch {
                at: Vec3::Z * z,
                radius: 0.05,
            };
            assert_eq!(all.covers(&[ball], &view, PHONE), seen);
        }
    }
}
