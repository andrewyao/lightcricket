//! The batter's eyes, and the broadcast cameras the replay cuts between.

use glam::camera::rh::proj::directx;
use glam::{Quat, Vec2, Vec3};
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

/// What the batter is watching.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    Bowler,
    Delivery,
    Shot,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Eyes {
    pub look: Vec3,
    /// The last target and the direction to it.
    last: (Focus, Vec3),
}

/// The batter's field of view, degrees.
const EYES_FOV: f32 = 58.0;
/// The furthest the batter looks down, radians below level: enough to
/// see the bat meet the ball low in the picture.
const LOOK_DOWN: f32 = 0.96;
/// Far enough over the shoulder to see an edge behind us on a wide screen.
const LOOK_ASIDE: f32 = 140.0_f32.to_radians();
/// Fastest turn off the bat, radians per second.
const TURN_SPEED: f32 = 10.0;

impl Eyes {
    pub fn new() -> Eyes {
        Eyes {
            look: Vec3::Z,
            last: (Focus::Bowler, Vec3::Z),
        }
    }

    /// Watch the bowler steadily, then match the incoming ball's movement
    /// frame for frame. At contact start the turn from the visible direction.
    pub fn follow(&mut self, eye: Vec3, at: Vec3, focus: Focus, dt: f32) {
        let want = (at - eye).normalize_or(self.look);
        if focus == Focus::Shot {
            self.look = turn_to_shot(self.direction(), want, dt);
        } else {
            let (previous, kept) = self.last;
            if focus == Focus::Delivery && previous == focus {
                self.look = Quat::from_rotation_arc(kept, want) * self.look;
            }
            let rate = if focus == Focus::Delivery { 30.0 } else { 8.0 };
            self.look = self
                .look
                .lerp(want, 1.0 - (-rate * dt).exp())
                .normalize_or(want);
        }
        self.last = (focus, want);
    }

    /// Watches from behind the batter instead: still while the ball comes,
    /// then after it off the bat.
    pub fn follow_from_behind(&mut self, at: Vec3, focus: Focus, dt: f32) {
        if focus == Focus::Shot {
            self.follow(BEHIND, at, focus, dt);
        } else {
            self.look = (BEHIND_LOOKS - BEHIND).normalize();
            self.last = (Focus::Bowler, self.look);
        }
    }

    pub fn view_from_behind(&self, aspect: f32) -> View {
        lens(BEHIND, BEHIND + self.direction(), aspect, BEHIND_FOV)
    }

    fn direction(&self) -> Vec3 {
        if self.last.0 == Focus::Shot {
            return self.look;
        }
        // Keep the pitch in sight until the ball comes off the bat.
        let mut dir = self.look;
        dir.z = dir.z.max(0.6);
        let level = Vec3::new(dir.x, 0.0, dir.z).length();
        dir.y = dir.y.max(-level * LOOK_DOWN.tan());
        dir
    }

    /// Through the batter's eyes, `moved` from where they are in the
    /// stance as the body strides, crouches and leans.
    pub fn view(&self, stance: &Stance, moved: Vec3, aspect: f32) -> View {
        let eye = stance.eyes() + moved;
        lens(eye, eye + self.direction(), aspect, EYES_FOV)
    }
}

/// Pan and tilt separately so a ball passing close by can't flip the view.
fn turn_to_shot(from: Vec3, to: Vec3, dt: f32) -> Vec3 {
    let angles = |v: Vec3| Vec2::new(v.x.atan2(v.z), v.y.atan2(v.x.hypot(v.z)));
    let start = angles(from);
    let mut target = angles(to);
    // Stay over the same shoulder if an edge crosses directly behind us.
    if target.x.abs() > LOOK_ASIDE && from.z < 0.0 {
        target.x = LOOK_ASIDE.copysign(from.x);
    }
    target.x = target.x.clamp(-LOOK_ASIDE, LOOK_ASIDE);
    target.y = target.y.clamp(-LOOK_DOWN, 1.2);
    let step = (target - start) * (1.0 - (-22.0 * dt).exp());
    let end = start + step.clamp_length_max(TURN_SPEED * dt);
    Quat::from_rotation_y(end.x) * Quat::from_rotation_x(-end.y) * Vec3::Z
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

/// How fast the replay runs up to the shot, and through a wicket.
const SLOW: f32 = 0.45;

/// The replay of `played`. Each cut carries on from the last, so nothing is
/// seen to happen twice, and what is one movement keeps one speed. The ball
/// is then followed as fast as it went.
pub fn cuts(played: &Played) -> Vec<Cut> {
    let start = -0.5;
    let near = played
        .bat
        .or(played.pads)
        .or(played.stumps)
        .or_else(|| played.path.crossing(0.0, 0.0))
        .unwrap_or(0.6);
    // Where the first cut ends, and what the second shows from there.
    let (cut, then) = if played.pads.is_some() || played.stumps.is_some() {
        let to = near.max(played.stumps.unwrap_or(near)) + 0.9;
        (near - 0.3, Some((Angle::SideOn, to, SLOW)))
    } else if played.bat.is_some() {
        (near + 0.35, Some((Angle::Chase, played.dead, 1.0)))
    } else {
        (near + 0.35, None)
    };
    let first = Cut {
        angle: Angle::Broadcast,
        from: start,
        to: cut,
        speed: SLOW,
    };
    let second = then.map(|(angle, to, speed)| Cut {
        angle,
        from: cut,
        to,
        speed,
    });
    [Some(first), second].into_iter().flatten().collect()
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
        Angle::SideOn => {
            // Wide enough for the stumps and the front of the pads, however
            // far down the pitch the batter stood.
            let (back, front) = (-0.3, played.stance.forward + 1.9);
            let (mid, half) = ((back + front) / 2.0, (front - back) / 2.0);
            let fov = 2.0 * (half / 6.5 / aspect.max(1e-3)).atan();
            lens(
                Vec3::new(-6.5 * side, 1.1, mid + 0.3),
                Vec3::new(0.0, 0.45, mid),
                aspect,
                fov.to_degrees().max(22.0),
            )
        }
        Angle::Chase => {
            let ball = played.path.at(t);
            let lag = played.path.at(t - 0.5);
            let from = Vec3::new(0.0, 3.0, -7.0);
            let eye = from + (lag - from) * 0.55 + Vec3::Y * 4.0;
            lens(eye, ball, aspect, 38.0)
        }
    }
}

/// Behind the batter: three metres back from the stumps and three up.
const BEHIND: Vec3 = Vec3::new(0.0, 3.0, -3.0);
/// The field of view from there in play, degrees: from the batter's feet to
/// over the bowler's head.
const BEHIND_FOV: f32 = 50.0;
/// Where it looks as the ball comes, that high at that range.
const BEHIND_LOOKS: Vec3 = Vec3::new(0.0, 1.0, 3.2);

/// The batter from behind, close, the way they face the bowler: a phone
/// swung at the screen goes the same way.
pub fn behind(aspect: f32) -> View {
    lens(BEHIND, Vec3::new(0.0, 0.95, 1.0), aspect, 42.0)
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
    fn an_edge_crossing_behind_stays_over_one_shoulder() {
        let stance = Stance::default();
        let eye = stance.eyes();
        let mut eyes = Eyes::new();
        for x in [1.0, -0.1] {
            let ball = eye + Vec3::new(x, -0.5, -10.0);
            for _ in 0..30 {
                let previous = eyes.look;
                eyes.follow(eye, ball, Focus::Shot, 1.0 / 60.0);
                assert!(previous.angle_between(eyes.look) <= TURN_SPEED / 60.0 + 1e-5);
            }
            let view = eyes.view(&stance, Vec3::ZERO, 16.0 / 9.0);
            let [u, v] = view.project(ball, [1280, 720]).unwrap();
            assert!(eyes.look.x > 0.0 && (0.0..1280.0).contains(&u) && (0.0..720.0).contains(&v));
        }
    }

    #[test]
    fn from_behind_the_batter_and_the_bowler_are_seen_then_the_ball_hit() {
        for aspect in [16.0 / 9.0, 1.0] {
            let mut eyes = Eyes::new();
            let size = [(720.0 * aspect) as u32, 720];
            let sees = |eyes: &Eyes, p: Vec3| {
                let view = eyes.view_from_behind(aspect);
                view.project(p, size).is_some_and(|[u, v]| {
                    (0.0..size[0] as f32).contains(&u) && (0.0..720.0).contains(&v)
                })
            };
            eyes.follow_from_behind(Vec3::new(0.0, 0.5, 1.0), Focus::Delivery, 1.0 / 60.0);
            for p in [
                Vec3::new(0.3, 0.0, 0.8),
                Vec3::new(0.3, 2.4, 1.0),
                Vec3::new(0.5, 0.0, 19.0),
                Vec3::new(0.5, 2.5, 19.0),
            ] {
                assert!(sees(&eyes, p), "{aspect} {p}");
            }
            for ball in [Vec3::new(-40.0, 9.0, 20.0), Vec3::new(30.0, 1.0, -8.0)] {
                for _ in 0..60 {
                    eyes.follow_from_behind(ball, Focus::Shot, 1.0 / 60.0);
                }
                assert!(sees(&eyes, ball), "{aspect} {ball}");
            }
        }
    }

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

    #[test]
    fn a_replay_never_goes_back_or_hurries() {
        use game::innings::Innings;
        use game::shot::{self, Key, Manner, Shot};
        use game::stance::Hand;
        let mut twice = 0;
        for seed in 0..60 {
            let mut innings = Innings::new(Default::default(), Hand::Right, seed);
            let d = innings.bowl();
            let mut stance = Stance::new(Hand::Right);
            stance.nudge(0, seed as i32 % 3 * 3);
            let shot = shot::ideal(&d.flight, &stance).map(|(ideal, _)| Shot {
                how: Manner::FULL,
                key: Key::ALL[seed as usize % 2],
                soft: false,
                pressed: ideal - 0.1 * (seed % 4) as f32,
            });
            let played = innings.play(&d, stance, shot.filter(|_| seed % 5 > 0));
            let cuts = cuts(&played);
            for c in &cuts {
                assert!(c.to > c.from && c.speed <= 1.0, "{seed} {c:?}");
            }
            for w in cuts.windows(2) {
                assert_eq!(w[0].to, w[1].from, "{seed}: carries on");
                twice += 1;
            }
            // Bat and ball meet, or the wicket falls, within one cut.
            for at in [played.bat, played.pads, played.stumps]
                .into_iter()
                .flatten()
            {
                assert!(
                    cuts.iter().any(|c| c.from < at - 0.04 && at + 0.3 < c.to),
                    "{seed} {at}: {cuts:?}"
                );
                // In the picture, on a wide screen and an upright phone.
                let cut = cuts.iter().find(|c| c.to > at).expect("a cut");
                for size in [[1280, 720], [390, 664]] {
                    let view = replay(cut.angle, &played, at, size[0] as f32 / size[1] as f32);
                    let [x, y] = view.project(played.path.at(at), size).expect("ahead");
                    assert!(
                        (0.0..size[0] as f32).contains(&x) && (0.0..size[1] as f32).contains(&y),
                        "{seed} {size:?} {:?}: {x} {y}",
                        cut.angle
                    );
                }
            }
        }
        assert!(twice > 20);
    }
}
