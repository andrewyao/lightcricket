//! The batter's eyes, and the broadcast cameras the replay cuts between.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::camera::rh::proj::directx;
use glam::{Quat, Vec2, Vec3};
use lightrender::View;
use lightrender::camera::NEAR;

use game::ground::{self, MID};
use game::play::{Outcome, Played};
use game::running::{End, Throw};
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
    /// The shot, or the stumps ahead, on a run to this end.
    Run(End),
    /// The shot, with a run done.
    Ran,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Eyes {
    pub look: Vec3,
    /// The last target and the direction to it.
    last: (Focus, Vec3),
    /// How fast the head is turning after a shot, round and up, in radians a
    /// second.
    turning: Vec2,
}

/// The batter's field of view, degrees.
const EYES_FOV: f32 = 58.0;
/// The furthest the batter looks down, radians below level: enough to
/// see the bat meet the ball low in the picture.
const LOOK_DOWN: f32 = 0.96;
/// Far enough over the shoulder to see an edge behind us on a wide screen.
const LOOK_ASIDE: f32 = 140.0_f32.to_radians();
/// How quickly the head turns after a shot: a critically damped spring, so
/// that it sets off and stops gently.
const TURN_RATE: f32 = 9.0;
/// And on a run or after one, where it may have to come right round.
const RUN_TURN_RATE: f32 = 6.0;

impl Eyes {
    pub fn new() -> Eyes {
        Eyes {
            look: Vec3::Z,
            last: (Focus::Bowler, Vec3::Z),
            turning: Vec2::ZERO,
        }
    }

    /// Watch the bowler steadily, then match the incoming ball's movement
    /// frame for frame. At contact start the turn from the visible direction.
    pub fn follow(&mut self, eye: Vec3, at: Vec3, focus: Focus, dt: f32) {
        let want = (at - eye).normalize_or(self.look);
        if matches!(focus, Focus::Shot | Focus::Ran) {
            let rate = if focus == Focus::Shot {
                TURN_RATE
            } else {
                RUN_TURN_RATE
            };
            (self.look, self.turning) =
                turn_to_shot(self.direction(), want, self.turning, rate, dt);
        } else if let Focus::Run(end) = focus {
            // Round from the way they run, so as never to turn through behind.
            let ahead = match end {
                End::Bowler => Vec3::ONE,
                End::Striker => Vec3::new(-1.0, 1.0, -1.0),
            };
            let from = self.direction() * ahead;
            let (look, turning) = turn_to_shot(from, want * ahead, self.turning, RUN_TURN_RATE, dt);
            (self.look, self.turning) = (look * ahead, turning);
        } else {
            self.turning = Vec2::ZERO;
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

    fn direction(&self) -> Vec3 {
        if matches!(self.last.0, Focus::Shot | Focus::Run(_) | Focus::Ran) {
            return self.look;
        }
        // Keep the pitch in sight until the ball comes off the bat.
        let mut dir = self.look;
        dir.z = dir.z.max(0.6);
        let level = Vec3::new(dir.x, 0.0, dir.z).length();
        dir.y = dir.y.max(-level * LOOK_DOWN.tan());
        dir
    }

    /// Watches as the bowler does, down the pitch the other way.
    pub fn follow_from_the_far_end(&mut self, eye: Vec3, at: Vec3, focus: Focus, dt: f32) {
        self.follow(end_for_end(eye), end_for_end(at), focus, dt);
    }

    /// From `eye` at the bowler's end, turned as `follow_from_the_far_end` has
    /// it, with a field of `fov` degrees.
    pub fn view_from_the_far_end(&self, eye: Vec3, aspect: f32, fov: f32) -> View {
        lens(eye, eye + end_for_end(self.direction()), aspect, fov)
    }

    /// Through the batter's eyes, `moved` from where they are in the
    /// stance as the body strides, crouches and leans.
    pub fn view(&self, stance: &Stance, moved: Vec3, aspect: f32) -> View {
        let eye = stance.eyes() + moved;
        lens(eye, eye + self.direction(), aspect, EYES_FOV)
    }
}

/// `p` as someone at the other end has it, who faces the other way.
fn end_for_end(p: Vec3) -> Vec3 {
    Vec3::new(-p.x, p.y, -p.z)
}

/// Pan and tilt separately so a ball passing close by can't flip the view.
fn turn_to_shot(from: Vec3, to: Vec3, turning: Vec2, rate: f32, dt: f32) -> (Vec3, Vec2) {
    let angles = |v: Vec3| Vec2::new(v.x.atan2(v.z), v.y.atan2(v.x.hypot(v.z)));
    let mut start = angles(from);
    let mut target = angles(to);
    // Stay over the same shoulder if an edge crosses directly behind us.
    if target.x.abs() > LOOK_ASIDE && from.z < 0.0 {
        target.x = LOOK_ASIDE.copysign(from.x);
    }
    target.x = target.x.clamp(-LOOK_ASIDE, LOOK_ASIDE);
    target.y = target.y.clamp(-LOOK_DOWN, 1.2);
    // Looking behind already, as when turning for another run: the short way.
    if from.z < 0.0 && (start.x - target.x).abs() > PI {
        start.x -= TAU.copysign(start.x);
    }
    let off = start - target;
    let change = (turning + rate * off) * dt;
    let decay = (-rate * dt).exp();
    let end = target + (off + change) * decay;
    let turning = (turning - rate * change) * decay;
    let look = Quat::from_rotation_y(end.x) * Quat::from_rotation_x(-end.y) * Vec3::Z;
    (look, turning)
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
    /// Square of the stumps a throw comes in to.
    ThrowIn,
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
        let to = run_out(played).map_or(played.dead, |throw| throw.released);
        (near + 0.35, Some((Angle::Chase, to, 1.0)))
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
    let third = run_out(played).map(|throw| Cut {
        angle: Angle::ThrowIn,
        from: throw.released,
        to: played.dead,
        speed: SLOW,
    });
    [Some(first), second, third].into_iter().flatten().collect()
}

/// The throw that ran a batter out, if one did.
fn run_out(played: &Played) -> Option<Throw> {
    let out = matches!(
        played.outcome,
        Outcome::Out(game::umpire::Dismissal::RunOut { .. })
    );
    played.throw.filter(|_| out)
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

/// What `angle` sees at `t` with the ball at `ball`, keeping `still` or not
/// as `from_behind` does.
pub fn replay(angle: Angle, played: &Played, t: f32, ball: Vec3, still: bool, aspect: f32) -> View {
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
            let (back, front) = (-0.3, played.stance.down() + 1.9);
            let (mid, half) = ((back + front) / 2.0, (front - back) / 2.0);
            let fov = 2.0 * (half / 6.5 / aspect.max(1e-3)).atan();
            lens(
                Vec3::new(-6.5 * side, 1.1, mid + 0.3),
                Vec3::new(0.0, 0.45, mid),
                aspect,
                fov.to_degrees().max(22.0),
            )
        }
        Angle::ThrowIn => match &played.throw {
            Some(throw) => at_the_stumps(throw, aspect),
            None => Shot::of(played).view(1.0, ball, aspect),
        },
        Angle::Chase => match with_the_ball(played, t, ball, aspect) {
            Some(view) if !still => view,
            _ => Shot::of(played).view(1.0, ball, aspect),
        },
    }
}

/// Behind the batter: three metres back from the stumps and three up.
const BEHIND: Vec3 = Vec3::new(0.0, 3.0, -3.0);
/// The field of view from there in play, degrees: from the batter's feet to
/// over the bowler's head.
const BEHIND_FOV: f32 = 50.0;
/// Where it looks as the ball comes, that high at that range.
const BEHIND_LOOKS: Vec3 = Vec3::new(0.0, 1.0, 3.2);

/// How a shot is watched from behind the batter. The camera draws back and
/// swings round to their far side from the ball, only as far as it takes to
/// have both in the picture: the batter low and to one side, the ball going
/// away on the other.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Shot {
    /// The middle of the batter.
    about: Vec3,
    /// The way the ball went: radians round from straight, + to +X.
    way: f32,
}

/// How far from the batter the camera draws back to, and how high above
/// their middle it goes.
const AFTER_BACK: f32 = 5.6;
const AFTER_UP: f32 = 2.6;
/// Radians below level it looks, with the batter in the picture.
const AFTER_DOWN: f32 = 0.14;
/// How long the camera takes to get there: for a straight hit, more for each
/// radian the ball goes round from straight, and more again for each past
/// square, so that an edge to the keeper does not spin the picture.
const AFTER_TAKES: f32 = 0.45;
const AFTER_SWING: f32 = 0.1;
const AFTER_ROUND: f32 = 0.45;
/// Seconds it takes to turn from the field to the stumps a throw comes to.
const TO_THE_STUMPS: f32 = 0.7;
/// Where a viewer who asks for less motion is cut to it, in seconds after
/// contact.
pub const AFTER_CUT: f32 = 0.35;

/// How far behind a ball out of the infield its camera follows, and how high
/// over the turf, with this share of the ball's own height added.
const WITH_BACK: f32 = 14.0;
const WITH_UP: f32 = 6.0;
/// For one that is fielded it goes back only this much more than the fielder
/// has still to run to it, between these, to have them both in the picture:
/// so it closes in as they get there.
const WITH_CHASER: f32 = 6.0;
const WITH_NEAREST: f32 = 7.0;
const WITH_FARTHEST: f32 = 24.0;
const WITH_RISE: f32 = 0.7;
const WITH_FOV: f32 = 40.0;
/// How much over a ball going for a boundary it looks, by the time it is at
/// the rope, and how far from the rope it starts to.
const WITH_CROWD: f32 = 2.4;
const WITH_CROWD_FROM: f32 = 14.0;
/// It stays this far inside the rope.
const WITH_INSIDE: f32 = 5.0;
/// And is steadied over this long either side of a bounce, in seconds.
const WITH_STEADY: f32 = 0.25;

/// When the ball `played` hit leaves the inner field, if it does: as far from
/// the striker as the ring is square of them. The ring itself runs on past
/// the bowler, where a ball is a speck before it is out of it.
pub fn leaves_the_infield(played: &Played) -> Option<f32> {
    let path = &played.path;
    let from = ((played.bat? - path.start) / game::ball::DT).ceil() as usize;
    (from..path.samples.len())
        .find(|&i| path.samples[i].with_y(0.0).length() > ground::RING)
        .map(|i| path.time(i))
}

/// Behind and above the ball `played` hit, now at `ball`, going the way it
/// was hit: from the moment it leaves the infield.
pub fn with_the_ball(played: &Played, t: f32, ball: Vec3, aspect: f32) -> Option<View> {
    let left = leaves_the_infield(played).filter(|&left| t >= left)?;
    let flat = |p: Vec3| p.with_y(0.0);
    let path = &played.path;
    let way = flat(path.at(left) - path.at(played.bat?)).normalize_or(Vec3::Z);
    const STEPS: i32 = 6;
    let steady = (-STEPS..=STEPS)
        .map(|i| path.at((t + WITH_STEADY * i as f32 / STEPS as f32).max(left)))
        .sum::<Vec3>()
        / (2 * STEPS + 1) as f32;
    let mid = Vec3::new(0.0, 0.0, MID);
    let near = match (&played.throw, &played.chase) {
        (Some(_), Some(c)) => {
            let left_to_run = (c.arrive - t) / (c.arrive - c.start).max(0.1);
            let away = c.from.distance(c.to) * left_to_run.clamp(0.0, 1.0);
            (away + WITH_CHASER).clamp(WITH_NEAREST, WITH_FARTHEST) / WITH_BACK
        }
        _ => 1.0,
    };
    let off = flat(steady) - way * WITH_BACK * near - mid;
    let eye = mid
        + off.clamp_length_max(ground::ROPE - WITH_INSIDE)
        + Vec3::Y * (WITH_UP * near + WITH_RISE * steady.y);
    // Up a little as it nears the rope, for the crowd to be in it too.
    let out = ground::from_centre(steady) - (ground::ROPE - WITH_CROWD_FROM);
    let lift = match played.throw {
        Some(_) => 0.0,
        None => WITH_CROWD * smooth(out / WITH_CROWD_FROM),
    };
    Some(lens(eye, ball + Vec3::Y * lift, aspect, WITH_FOV))
}

/// How far square of the stumps a throw is watched from, how high, and how
/// wide.
const SQUARE_OFF: f32 = 9.5;
const SQUARE_UP: f32 = 2.3;
const SQUARE_FOV: f32 = 36.0;

/// Square of the stumps `throw` comes in to, on the far side from it, with
/// the crease and the last few strides to it in the picture.
fn at_the_stumps(throw: &Throw, aspect: f32) -> View {
    let side = if throw.from.x > 0.0 { -1.0 } else { 1.0 };
    let up_the_pitch = if throw.end == End::Striker { 1.0 } else { -1.0 };
    let look = Vec3::new(0.0, 0.8, throw.end.z() + up_the_pitch * 1.7);
    // Turned on its side a picture is as wide as it was high.
    let fov = SQUARE_FOV * (1.2 / aspect).clamp(1.0, 1.9);
    let eye = look.with_y(SQUARE_UP) + Vec3::X * side * SQUARE_OFF;
    lens(eye, look, aspect, fov)
}

/// Whether the umpire has something to signal once `played` is over.
pub fn signals(played: &Played) -> bool {
    played.extra.is_some()
        || matches!(
            played.outcome,
            Outcome::Four | Outcome::Six | Outcome::Out(_)
        )
}

/// The umpire giving the decision, from in front and to one side, clear of the
/// batters and of whoever took the throw.
pub fn umpire(played: &Played, t: f32, aspect: f32) -> Option<View> {
    let there = signals(played) && t >= played.dead + crate::people::DECIDES;
    let at = crate::people::umpire_at(&played.delivery);
    there.then(|| {
        lens(
            // Past the batter in the crease in front of them.
            at + Vec3::new(1.9 * at.x.signum(), 1.6, -2.2),
            // Low in the picture, for the hand to be clear of the words, and
            // lower on a phone on its side, where they are bigger.
            at + Vec3::Y * if aspect > 2.0 { 2.3 } else { 2.0 },
            aspect,
            54.0,
        )
    })
}

/// Over the bowler's shoulder: how high, and how far behind them.
const OVER_UP: f32 = 3.3;
const OVER_BACK: f32 = 6.0;

/// Where a bowler with their feet at `feet` is watched from: behind and above.
pub fn over_the_shoulder(feet: Vec3) -> Vec3 {
    feet + Vec3::new(0.0, OVER_UP, OVER_BACK)
}

/// How much of the picture goes over the batter's head, in radians, and how
/// high up the bowler it starts.
const OVER_THE_BATTER: f32 = 0.06;
const BOWLER_FROM: f32 = 0.95;

/// `view`, `much` (0 to 1) of the way to having both the batter and, from the
/// waist up, the bowler at `feet` in the picture.
pub fn with_the_bowler(view: &View, feet: Vec3, much: f32, aspect: f32) -> View {
    let eye = view.eye;
    let below = |p: Vec3| (eye.y - p.y).atan2(eye.z - p.z);
    let foot = below(feet + Vec3::Y * BOWLER_FROM);
    let top = below(BATTER_TOP) - OVER_THE_BATTER;
    let look = -view.view.row(2).truncate();
    let was = (1.0 / view.proj.y_axis.y).atan();
    let half = was.max((foot - top) / 2.0);
    let down = (-look.y).asin();
    let lower = (foot - half - down).max(0.0) * much;
    let along = look.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let down = down + lower;
    let look = along * down.cos() - Vec3::Y * down.sin();
    let half = was + (half - was) * much;
    lens(eye, eye + look, aspect, 2.0 * half.to_degrees())
}

/// The field of view from `eye` at the bowler's end, degrees: narrow at the
/// far end of the run-up, so that the pitch is as big in the picture from
/// there, or `wide` once the ball is hit, 0 to 1. More is seen on a screen held
/// upright, for its width.
pub fn bowlers_fov(eye: Vec3, wide: f32, aspect: f32) -> f32 {
    const CLOSE: f32 = 9.0;
    let near = 2.0 * (CLOSE / 2.0 / (eye.z - MID).max(6.0)).atan().to_degrees();
    let near = (near * (1.0 / aspect).clamp(1.0, 1.6)).min(EYES_FOV);
    near + (EYES_FOV - near) * smooth(wide)
}

/// The top of what is seen as a spot on the pitch is picked: the batter's
/// helmet.
const BATTER_TOP: Vec3 = Vec3::new(0.0, 1.95, 1.2);
/// How far either side of the middle is in the picture at the least: where a
/// ball may be aimed, and room for the words beside it.
const ROOM_ACROSS: f32 = 1.33;

/// The part of the picture with nothing else over it, as shares of it: from
/// this far down it to that, and about this far across.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Clear {
    pub top: f32,
    pub bottom: f32,
    pub middle: f32,
}

impl Default for Clear {
    fn default() -> Clear {
        Clear {
            top: 0.0,
            bottom: 1.0,
            middle: 0.5,
        }
    }
}

/// The batter's end of the pitch from the bowler's `eye`, as through a pair of
/// binoculars: down to `near` metres from the stumps, as big as goes in the
/// `clear` part of the picture.
pub fn through_binoculars(eye: Vec3, near: f32, clear: Clear, aspect: f32) -> View {
    let foot = Vec3::new(0.0, 0.0, near);
    let below = |p: Vec3| (eye.y - p.y).atan2(eye.z - p.z);
    let (far_down, near_down) = (below(BATTER_TOP), below(foot));
    // Of half the picture, up from its middle.
    let [top, bottom] = [clear.top, clear.bottom].map(|share| 1.0 - 2.0 * share);
    let tall = (near_down - far_down).tan() / (top - bottom).max(0.1);
    let wide = ROOM_ACROSS / eye.distance(foot) / aspect.max(1e-3);
    let half = tall.max(wide);
    // The pitch in the middle of what is clear.
    let middle = (top + bottom) / 2.0;
    let down = (near_down + far_down) / 2.0 + (middle * half).atan();
    let along = (foot - eye).with_y(0.0).normalize_or(Vec3::NEG_Z);
    // And across: the further left that is, the further right it looks.
    let aside = ((1.0 - 2.0 * clear.middle) * half * aspect).atan();
    let along = Quat::from_rotation_y(-aside) * along;
    let look = along * down.cos() - Vec3::Y * down.sin();
    lens(eye, eye + look, aspect, 2.0 * half.atan().to_degrees())
}

/// From `a` to `b`, which is from the same place, `s` of the way: as a lens
/// zooms, as much closer in each moment.
pub fn zoomed(a: &View, b: &View, s: f32, aspect: f32) -> View {
    let look = |v: &View| -v.view.row(2).truncate();
    let half = |v: &View| 1.0 / v.proj.y_axis.y;
    let way = look(a).lerp(look(b), s);
    let half = half(a) * (half(b) / half(a)).powf(s);
    lens(a.eye, a.eye + way, aspect, 2.0 * half.atan().to_degrees())
}

/// The place on the ground, (x, z), that is at `at` in `view`, as shares of the
/// picture from its top left, if it is not the sky.
pub fn on_the_ground(view: &View, [x, y]: [f32; 2]) -> Option<Vec2> {
    let near = Vec3::new(2.0 * x - 1.0, 1.0 - 2.0 * y, 1.0);
    let way = view.view_proj().inverse().project_point3(near) - view.eye;
    (way.y < -1e-6).then(|| {
        let p = view.eye - way * (view.eye.y / way.y);
        Vec2::new(p.x, p.z)
    })
}

impl Shot {
    fn of(played: &Played) -> Shot {
        let from = played.bat.unwrap_or(0.0);
        let went = played.path.at(from + 0.5) - played.path.at(from);
        Shot {
            about: played.stance.feet() + Vec3::Y,
            way: went.x.atan2(went.z),
        }
    }

    /// Seconds from contact until the camera is there.
    fn takes(&self) -> f32 {
        let way = self.way.abs();
        AFTER_TAKES + AFTER_SWING * way + AFTER_ROUND * (way - FRAC_PI_2).max(0.0)
    }

    /// `u` of the way, 0 to 1, from the view the ball was faced in.
    fn view(&self, u: f32, ball: Vec3, aspect: f32) -> View {
        self.turned(u, ball, None, aspect)
    }

    /// That, turned `by` of the way to look at a place.
    fn turned(&self, u: f32, ball: Vec3, towards: Option<(Vec3, f32)>, aspect: f32) -> View {
        let half = 0.5 * BEHIND_FOV.to_radians();
        let wide = 2.0 * (half.tan() * aspect).atan();
        // The batter and the ball this far apart, seen from the batter's side.
        let apart = (wide * 0.6).min(0.8);
        let round = self.way.signum() * (self.way.abs() - apart).max(0.0);
        let from = BEHIND - self.about;
        let start = Vec2::new(from.x, from.z);
        let swung = (-start.x).atan2(-start.y);
        let turn = swung + (round - swung) * u;
        let back = start.length() + (AFTER_BACK - start.length()) * u;
        let up = from.y + (AFTER_UP - from.y) * u;
        let eye = self.about + Vec3::new(-turn.sin() * back, up, -turn.cos() * back);
        let angles = |v: Vec3| Vec2::new(v.x.atan2(v.z), v.y.atan2(v.x.hypot(v.z)));
        let there = Vec2::new((round + self.way) / 2.0, -AFTER_DOWN);
        let faced = angles(BEHIND_LOOKS - BEHIND);
        let mut look = faced + (there - faced) * u;
        let to = angles(ball - eye);
        // A ball hit high stays under the top of the picture.
        let fov = BEHIND_FOV;
        look.y = look
            .y
            .max((to.y - 0.36 * fov.to_radians()) * u + look.y * (1.0 - u));
        if let Some((at, by)) = towards {
            let off = angles(at - eye) - look;
            // The short way round.
            look += Vec2::new((off.x + PI).rem_euclid(TAU) - PI, off.y) * by;
        }
        let dir = Quat::from_rotation_y(look.x) * Quat::from_rotation_x(-look.y) * Vec3::Z;
        lens(eye, eye + dir, aspect, fov)
    }
}

/// From behind the batter in play: still while the ball comes, so that it is
/// always judged from the same place, then drawing back to show where it was
/// hit. It stays with the batter however far the ball goes, and turns to the
/// stumps a throw comes in to if they are running. With `still`, for a viewer
/// who asks for less motion, it cuts to the view of both and stays.
pub fn from_behind(hit: Option<(&Played, f32)>, ball: Vec3, still: bool, aspect: f32) -> View {
    let ahead = (BEHIND_LOOKS - BEHIND).normalize();
    let faced = lens(BEHIND, BEHIND + ahead, aspect, BEHIND_FOV);
    let Some((played, since)) = hit else {
        return faced;
    };
    let shot = Shot::of(played);
    if still {
        return if since < AFTER_CUT {
            faced
        } else {
            shot.view(1.0, ball, aspect)
        };
    }
    let t = played.bat.unwrap_or(0.0) + since;
    let throw = played.throw.filter(|_| !played.legs.is_empty());
    let to = throw.map(|throw| {
        let stumps = Vec3::new(0.0, 0.8, throw.end.z());
        (stumps, smooth((t - throw.released) / TO_THE_STUMPS))
    });
    shot.turned(smooth(since / shot.takes()), ball, to, aspect)
}

pub(crate) fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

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

/// How near the picture's edges, as shares of it, words over someone may come:
/// left and right, the top, and the bottom, clear of the button to run.
const WORDS_WITHIN: ([f32; 2], [f32; 2]) = ([0.18, 0.88], [0.0, 0.55]);

/// Where words over `p` go in `view`, as shares of the picture from its top
/// left, and whether `p` is there. If it is out of the picture they go to the
/// edge nearest it.
pub fn words_over(view: &View, p: Vec3) -> ([f32; 2], bool) {
    let ([left, right], [top, bottom]) = WORDS_WITHIN;
    let Some([x, y]) = view.project(p, [1, 1]) else {
        let aside = view.view.transform_point3(p).x;
        return ([if aside < 0.0 { left } else { right }, top], false);
    };
    let at = [x.clamp(left, right), y.clamp(top, bottom)];
    (at, at == [x, y])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_on_the_pitch_is_picked_where_it_is_seen() {
        // A computer, and a phone held each way and a small one.
        for (aspect, [top, bottom, middle]) in [
            (1.6, [0.08, 0.72, 0.5]),
            (0.46, [0.15, 0.66, 0.5]),
            (0.56, [0.12, 0.6, 0.5]),
            (2.16, [0.18, 0.8, 0.4]),
        ] {
            let clear = Clear {
                top,
                bottom,
                middle,
            };
            // From the mark of a quick and of a spinner, either side of the
            // stumps: their own eyes, and over their shoulder.
            for (near, mark) in [(11.6, 36.0), (7.6, 24.9)] {
                for eye in [
                    Vec3::new(-0.57, 1.75, mark),
                    Vec3::new(0.57, 1.75, mark),
                    over_the_shoulder(Vec3::new(-0.57, 0.0, mark)),
                ] {
                    let near_to = through_binoculars(eye, near, clear, aspect);
                    assert_eq!(near_to.eye, eye);
                    let seen = |p: Vec3| near_to.project(p, [1, 1]).expect("in front");
                    for x in [-0.8, -0.1, 0.0, 0.8] {
                        for z in [0.6, 3.0, near - 0.6] {
                            let at = seen(Vec3::new(x, 0.0, z));
                            assert!(at[0] > 0.0 && at[0] < 1.0, "{at:?}");
                            assert!(at[1] > top && at[1] < bottom, "{at:?}");
                            let spot = on_the_ground(&near_to, at).expect("the ground");
                            assert!(spot.distance(Vec2::new(x, z)) < 0.03, "{spot}");
                        }
                    }
                    // The batter is all in it, and off is to the left of a bowler.
                    assert!(seen(BATTER_TOP)[1] >= top - 0.02);
                    let foot = seen(Vec3::new(0.0, 0.0, near))[0];
                    assert!((foot - middle).abs() < 0.02, "{foot}");
                    assert!(seen(Vec3::NEG_X)[0] < seen(Vec3::X)[0]);
                    assert!(on_the_ground(&near_to, [0.5, -3.0]).is_none(), "the sky");
                }
            }
        }
    }

    #[test]
    fn an_edge_crossing_behind_stays_over_one_shoulder() {
        let stance = Stance::default();
        let eye = stance.eyes();
        let mut eyes = Eyes::new();
        for x in [1.0, -0.1] {
            let ball = eye + Vec3::new(x, -0.5, -10.0);
            for _ in 0..60 {
                let previous = eyes.look;
                eyes.follow(eye, ball, Focus::Shot, 1.0 / 60.0);
                // No faster than a head turns, and never a jump.
                let turned = previous.angle_between(eyes.look);
                assert!(turned < 9.0 / 60.0, "{turned}");
            }
            let view = eyes.view(&stance, Vec3::ZERO, 16.0 / 9.0);
            let [u, v] = view.project(ball, [1280, 720]).unwrap();
            assert!(eyes.look.x > 0.0 && (0.0..1280.0).contains(&u) && (0.0..720.0).contains(&v));
        }
    }

    /// Balls hit all round the ground by either hand, each with how it went.
    fn hits() -> Vec<Played> {
        use game::innings::Innings;
        use game::shot::{self, Key, Manner, Shot};
        use game::stance::Hand;
        let mut hits = Vec::new();
        for seed in 0..80 {
            let hand = [Hand::Right, Hand::Left][seed as usize % 2];
            let mut innings = Innings::new(Default::default(), hand, seed);
            let d = innings.bowl();
            let stance = Stance::new(hand);
            let shot = shot::ideal(&d.flight, &stance).map(|(ideal, _)| Shot {
                how: Manner::FULL,
                key: [Key::Any, Key::Left, Key::Right][seed as usize % 3],
                soft: seed % 7 == 0,
                pressed: ideal + 0.05 * (seed % 4) as f32 - 0.05,
            });
            let played = innings.play(&d, stance, shot);
            hits.extend(played.bat.is_some().then_some(played));
        }
        assert!(hits.len() > 40, "{}", hits.len());
        hits
    }

    const SCREENS: [[u32; 2]; 3] = [[1440, 900], [390, 844], [844, 390]];

    fn sees(view: &View, p: Vec3, size: [u32; 2]) -> bool {
        view.project(p, size).is_some_and(|[u, v]| {
            (0.0..size[0] as f32).contains(&u) && (0.0..size[1] as f32).contains(&v)
        })
    }

    #[test]
    fn over_the_shoulder_the_bowler_and_the_batter_are_both_seen_all_the_way_in() {
        for size in SCREENS {
            let aspect = size[0] as f32 / size[1] as f32;
            for from in 20..37 {
                let feet = Vec3::new(-0.57, 0.0, from as f32);
                let eye = over_the_shoulder(feet);
                let ahead = lens(
                    eye,
                    Vec3::new(0.0, 0.5, 3.5),
                    aspect,
                    bowlers_fov(eye, 0.0, aspect),
                );
                let view = with_the_bowler(&ahead, feet, 1.0, aspect);
                for p in [
                    BATTER_TOP,
                    Vec3::Z,
                    feet + Vec3::Y * 1.0,
                    feet + Vec3::Y * 1.8,
                ] {
                    assert!(sees(&view, p, size), "{p} from {from} on {size:?}");
                }
                let same = with_the_bowler(&ahead, feet, 0.0, aspect).view_proj();
                assert!(same.abs_diff_eq(ahead.view_proj(), 1e-2));
            }
        }
    }

    #[test]
    fn from_behind_the_ball_is_always_faced_from_the_same_place() {
        for [w, h] in SCREENS {
            let aspect = w as f32 / h as f32;
            let faced = from_behind(None, Vec3::ZERO, false, aspect);
            for p in [
                Vec3::new(0.3, 0.0, 0.8),
                Vec3::new(0.3, 2.4, 1.0),
                Vec3::new(0.5, 0.0, 19.0),
                Vec3::new(0.5, 2.5, 19.0),
            ] {
                assert!(sees(&faced, p, [w, h]), "{aspect} {p}");
            }
            for p in hits() {
                let ball = p.path.at(p.bat.unwrap());
                let met = from_behind(Some((&p, 0.0)), ball, false, aspect);
                assert!(met.eye.abs_diff_eq(faced.eye, 1e-5));
                assert!(met.view.abs_diff_eq(faced.view, 1e-5));
                assert!(met.proj.abs_diff_eq(faced.proj, 1e-5));
            }
        }
    }

    #[test]
    fn a_shot_is_seen_with_the_batter_who_hit_it() {
        for size in SCREENS {
            let aspect = size[0] as f32 / size[1] as f32;
            for p in hits() {
                let bat = p.bat.unwrap();
                let batter = p.stance.feet() + Vec3::Y * 1.2;
                let takes = Shot::of(&p).takes();
                for still in [false, true] {
                    let mut was: Option<View> = None;
                    let end = (p.dead - bat + 0.5).min(8.0);
                    for i in 0..(end * 60.0) as i32 {
                        let s = i as f32 / 60.0;
                        let ball = p.path.at(bat + s);
                        let view = from_behind(Some((&p, s)), ball, still, aspect);
                        let way = |v: &View| -v.view.row(2).truncate();
                        let why = format!("{size:?} still={still} {:?} at {s:.2}", p.outcome);
                        if s > takes {
                            assert!(sees(&view, ball, size), "{why}: no ball at {ball}");
                        }
                        // Both, but it looks up from the batter to one hit high.
                        if s < takes || ball.y < 6.0 {
                            assert!(sees(&view, batter, size), "{why}: no batter, ball {ball}");
                        }
                        // Never a cut.
                        if let Some(was) = was
                            && !still
                        {
                            let turned = way(&was).angle_between(way(&view));
                            assert!(turned < 4.0 / 60.0, "{why}: turns {turned}");
                            let moved = was.eye.distance(view.eye);
                            assert!(moved < 0.45, "{why}: moves {moved}");
                        }
                        was = Some(view);
                    }
                }
            }
        }
    }

    #[test]
    fn a_ball_looks_smaller_the_further_it_goes() {
        let mut far = 0;
        for p in hits() {
            let bat = p.bat.unwrap();
            let takes = Shot::of(&p).takes();
            let until = p.live.unwrap_or(p.dead).min(p.dead) - bat - 0.02;
            // As it shows: its size over how deep in the picture it is.
            let size = |s: f32| {
                let ball = p.path.at(bat + s);
                let view = from_behind(Some((&p, s)), ball, false, 1.6);
                1.0 / ball.distance(view.eye)
            };
            if until < takes + 0.3 || p.path.vel(bat + 0.1).z < 0.0 {
                continue;
            }
            far += 1;
            assert!(size(until) < size(takes), "{:?}", p.outcome);
        }
        assert!(far > 20, "{far}");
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
                    let view = replay(
                        cut.angle,
                        &played,
                        at,
                        played.path.at(at),
                        false,
                        size[0] as f32 / size[1] as f32,
                    );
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

    #[test]
    fn words_over_someone_stay_in_the_picture_on_their_side() {
        let view = from_behind(None, Vec3::ZERO, false, 1.6);
        let ([x, y], there) = words_over(&view, Vec3::new(0.0, 2.0, 18.0));
        assert!(there && (x - 0.5).abs() < 0.1 && y < 0.55, "{x} {y}");
        // The world's +x is the screen's left, ahead or behind the eye.
        for z in [10.0, -30.0] {
            for (across, side) in [(60.0, 0.18), (-60.0, 0.88)] {
                let ([x, _], there) = words_over(&view, Vec3::new(across, 2.0, z));
                assert!(!there && x == side, "{across} {z}: {x}");
            }
        }
    }
}
