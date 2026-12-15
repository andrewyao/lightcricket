//! The batter's eyes, and the broadcast cameras the replay cuts between.

use glam::camera::rh::proj::directx;
use glam::{Quat, Vec3};
use lightrender::View;
use lightrender::camera::NEAR;

use game::ground::MID;
use game::play::Played;
use game::stance::Stance;

/// A view from `eye` at `target` with a vertical field of `fov` degrees.
pub fn lens(eye: Vec3, target: Vec3, aspect: f32, fov: f32) -> View {
    let mut v = View::look(eye, target, aspect);
    v.proj = directx::perspective_infinite_reverse(fov.to_radians(), aspect.max(1e-3), NEAR);
    v
}

/// Where the batter is looking: a direction from the eyes, turned toward
/// what they watch at a rate, as eyes track rather than jump.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Eyes {
    pub look: Vec3,
    /// What they kept up with last, and the way to it.
    kept: Option<(u8, Vec3)>,
}

/// The batter's field of view, degrees.
const EYES_FOV: f32 = 58.0;
/// The furthest the batter looks down, radians below level: enough to
/// see the bat meet the ball low in the picture.
const LOOK_DOWN: f32 = 0.5;
impl Eyes {
    pub fn new() -> Eyes {
        Eyes {
            look: Vec3::new(0.0, 0.0, 1.0),
            kept: None,
        }
    }

    /// From `eye`, turns toward `at`, `dt` seconds on, closing at `rate`
    /// a second. Keeping up with the same thing as last call, `keep_up`,
    /// they also turn as far as it has moved, so they stay on it however
    /// fast it goes; a new thing they turn to.
    pub fn follow(&mut self, eye: Vec3, at: Vec3, rate: f32, keep_up: Option<u8>, dt: f32) {
        let want = (at - eye).normalize_or(self.look);
        if let (Some(now), Some((then, kept))) = (keep_up, self.kept)
            && now == then
        {
            self.look = Quat::from_rotation_arc(kept, want) * self.look;
        }
        self.kept = keep_up.map(|k| (k, want));
        self.look = self
            .look
            .lerp(want, 1.0 - (-rate * dt).exp())
            .normalize_or(want);
    }

    /// Through the batter's eyes, `moved` from where they are in the
    /// stance as the body strides, crouches and leans.
    pub fn view(&self, stance: &Stance, moved: Vec3, aspect: f32) -> View {
        let eye = stance.eyes() + moved;
        // Never behind the head, nor steeper than `LOOK_DOWN`.
        let mut dir = self.look;
        dir.z = dir.z.max(0.6);
        let level = Vec3::new(dir.x, 0.0, dir.z).length();
        dir.y = dir.y.max(-level * LOOK_DOWN.tan());
        lens(eye, eye + dir, aspect, EYES_FOV)
    }
}

impl Default for Eyes {
    fn default() -> Eyes {
        Eyes::new()
    }
}

/// A replay camera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Angle {
    /// High behind the bowler's arm, zoomed on the striker.
    Broadcast,
    /// Following the ball off the bat.
    Chase,
    /// Low, square of the wicket, close on the stumps and pads.
    SideOn,
}

/// One cut of the replay: the stretch of ball time it shows, and how
/// fast.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Cut {
    pub angle: Angle,
    pub from: f32,
    pub to: f32,
    pub speed: f32,
}

impl Cut {
    fn seconds(&self) -> f32 {
        (self.to - self.from) / self.speed
    }
}

/// The replay of `played`.
pub fn cuts(played: &Played) -> Vec<Cut> {
    let start = -0.5;
    let near = played
        .bat
        .or(played.pads)
        .or(played.stumps)
        .or_else(|| played.path.crossing(0.0, 0.0))
        .unwrap_or(0.6);
    let mut out = vec![Cut {
        angle: Angle::Broadcast,
        from: start,
        to: near + 0.35,
        speed: 0.45,
    }];
    if let Some(bat) = played.bat {
        if played.stumps.is_some() {
            out.push(Cut {
                angle: Angle::SideOn,
                from: bat - 0.15,
                to: played.dead,
                speed: 0.35,
            });
        } else {
            let long = played.dead - bat;
            out.push(Cut {
                angle: Angle::Chase,
                from: bat,
                to: played.dead,
                speed: if long > 4.0 { 1.5 } else { 1.0 },
            });
        }
    } else if played.pads.is_some() || played.stumps.is_some() {
        out.push(Cut {
            angle: Angle::SideOn,
            from: near - 0.3,
            to: near + 0.9,
            speed: 0.3,
        });
    }
    out
}

pub fn length(cuts: &[Cut]) -> f32 {
    cuts.iter().map(Cut::seconds).sum()
}

/// The cut showing `r` seconds into the replay, and the ball time it
/// shows. None once it has all played.
pub fn at(cuts: &[Cut], mut r: f32) -> Option<(Cut, f32)> {
    for c in cuts {
        if r < c.seconds() {
            return Some((*c, c.from + r * c.speed));
        }
        r -= c.seconds();
    }
    None
}

/// What `angle` sees at ball time `t`.
pub fn replay(angle: Angle, played: &Played, t: f32, aspect: f32) -> View {
    let side = played.stance.hand.side();
    match angle {
        Angle::Broadcast => lens(
            Vec3::new(0.4, 5.2, 46.0),
            Vec3::new(0.0, 0.85, 0.6),
            aspect,
            7.5,
        ),
        Angle::SideOn => lens(
            Vec3::new(-6.5 * side, 1.1, 0.9),
            Vec3::new(0.0, 0.45, 0.6),
            aspect,
            22.0,
        ),
        Angle::Chase => {
            let ball = played.path.at(t);
            let lag = played.path.at(t - 0.5);
            let from = Vec3::new(0.0, 3.0, -7.0);
            let eye = from + (lag - from) * 0.55 + Vec3::Y * 4.0;
            lens(eye, ball, aspect, 38.0)
        }
    }
}

/// Slowly round the ground, for the menu.
pub fn orbit(seconds: f32, aspect: f32) -> View {
    let a = seconds * 0.05;
    let eye = Vec3::new(a.sin() * 48.0, 16.0, MID + a.cos() * 48.0);
    lens(eye, Vec3::new(0.0, 0.5, MID), aspect, 50.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_replay_plays_its_cuts_in_order_then_ends() {
        let cuts = [
            Cut {
                angle: Angle::Broadcast,
                from: -0.5,
                to: 0.5,
                speed: 0.5,
            },
            Cut {
                angle: Angle::Chase,
                from: 0.5,
                to: 3.5,
                speed: 1.0,
            },
        ];
        assert_eq!(length(&cuts), 5.0);
        assert_eq!(at(&cuts, 1.0), Some((cuts[0], 0.0)));
        assert_eq!(at(&cuts, 3.0), Some((cuts[1], 1.5)));
        assert_eq!(at(&cuts, 5.1), None);
    }
}
