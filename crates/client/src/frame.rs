//! One frame: what the session shows at a moment, and from where.

use glam::{Mat4, Vec2, Vec3};
use lightrender::figure::{self, Figure, Joint};
use lightrender::{Grade, Instance, Placed, SceneDraw, Veil, View};

use game::ball::Flight;
use game::delivery::{Delivery, Length, aims};
use game::fielding::Role;
use game::ground::STUMP_HEIGHT;
use game::play::Played;
use game::running::End;
use game::shot::{self, Shot, Stroke};
use game::stance::{Hand, Stance};

use crate::camera::{self, Angle, Eyes, Focus};
use crate::crowd;
use crate::kit::{BatPose, ball, bat, wicket};
use crate::map;
use crate::nation::Sides;
use crate::people::{self, Crosses, Look};
use crate::session::{Person, Phase, Session};
use crate::spell::Across;
use crate::stadium;
use crate::swing::{self, Backlift, Body};

/// What a frame draws, owned.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub instances: Vec<Instance>,
    pub veils: Vec<Veil>,
    pub figures: Vec<Figure>,
    pub models: Vec<Placed>,
    pub env: Option<lightrender::Environment>,
    pub seconds: f32,
    /// Where the ball is.
    pub ball: Vec3,
    /// Just over the other batter's head.
    pub partner: Vec3,
}

impl Scene {
    pub fn draw(&self) -> SceneDraw<'_> {
        SceneDraw {
            instances: &self.instances,
            models: &self.models,
            figures: &self.figures,
            wedges: &[],
            veils: &self.veils,
            lights: &[],
            env: self.env.unwrap_or_else(stadium::environment),
            seconds: self.seconds,
        }
    }
}

/// A ball at one moment, from wherever it is watched.
#[derive(Copy, Clone, Debug)]
pub struct Moment<'a> {
    pub delivery: &'a Delivery,
    pub played: Option<&'a Played>,
    pub stance: Stance,
    pub shot: Option<(Shot, Stroke)>,
    pub backlift: Backlift,
    /// When a phone's swing was told of: its bat sets off then, whenever the
    /// press is judged to be.
    pub told: Option<f32>,
    /// Seconds from release.
    pub t: f32,
    /// Seen through the batter's eyes: no batter drawn.
    pub first_person: bool,
    pub sides: Sides,
    /// Whoever faces the ball, and the other batter.
    pub batters: [Look; 2],
    /// For someone who asks for less motion.
    pub still: bool,
}

/// Everything at `m`, the ground included.
pub fn scene(ground: &[Instance], m: &Moment, seconds: f32) -> Scene {
    scene_as(ground, m, seconds, None)
}

/// How a ball is seen as the player bowls it.
#[derive(Copy, Clone, Debug)]
pub struct Bowling {
    /// From the bowler's own eyes, and not over their shoulder.
    pub within: bool,
    /// Where it is meant to land, if they have come to that.
    pub spot: Option<Vec2>,
    pub across: Across,
    /// How near the pitch is seen, 0 to 1, to pick a spot on it.
    pub zoomed: f32,
    /// How much wider it is seen over their shoulder than they bowl it, 0 to 1,
    /// for the bowler to be in the picture too.
    pub widened: f32,
}

/// The same, as the player bowls it if they do: of the bowler only the arms, if
/// through their eyes.
fn scene_as(ground: &[Instance], m: &Moment, seconds: f32, bowling: Option<&Bowling>) -> Scene {
    let mut instances = ground.to_vec();
    let mood = crowd::mood(m);
    crowd::tell(&mood, &mut instances);
    let broken = m
        .played
        .and_then(|p| p.stumps)
        .filter(|&s| m.t >= s)
        .map(|s| {
            let x = m.played.map_or(0.0, |p| p.path.at(s).x);
            (m.t - s, x)
        });
    // A throw comes at them from any side; near enough, straight on.
    let run_out = m
        .played
        .and_then(Played::run_out_at)
        .filter(|&(at, _)| m.t >= at)
        .map(|(at, end)| (end, (m.t - at, 0.0)));
    let down = |end| run_out.filter(|&(e, _)| e == end).map(|(_, b)| b);
    instances.extend(wicket(End::Striker.z(), broken.or(down(End::Striker))));
    instances.extend(wicket(End::Bowler.z(), down(End::Bowler)));
    let path = m.played.map_or(&m.delivery.flight, |p| &p.path);
    let held = if m.t < 0.0 {
        Some(match bowling {
            Some(b) => people::ball_held_by(&bowler_at(m, b, m.t), m.delivery, m.t),
            None => people::ball_in_hand(m.delivery, m.t),
        })
    } else {
        m.played.and_then(|p| people::held(p, m.t))
    };
    let at = held.unwrap_or_else(|| path.at(m.t));
    let mut veils = Vec::new();
    // Off the bat it leaves a longer streak, and is drawn a little bigger,
    // the same size however far it goes.
    let hit = off_the_bat(m);
    let size = hit.map_or(1.0, |(_, since)| {
        1.0 + (HIT_SIZE - 1.0) * (since / GROWS_IN).clamp(0.0, 1.0)
    });
    let mut leather = ball(resting(at, size));
    leather.model *= Mat4::from_scale(Vec3::splat(size));
    if held.is_none() {
        // Cosmetic seam rotation, independent of the simulated flight.
        leather.model *= Mat4::from_rotation_x(m.t * 48.0);
        let streak = match hit {
            Some((_, since)) => Streak {
                long: since.min(HIT_STREAK),
                wide: 1.4 * size,
                color: [1.0, 0.42, 0.3, 0.6],
            },
            None => Streak::BOWLED,
        };
        veils = trail(|t| path.at(t), m.t, path.vel(m.t), streak);
    }
    instances.push(leather);
    let (mut pose, body) = swung(m, m.first_person);
    let mut figures = people::others(m.delivery, m.played, m.sides, m.batters[1], m.t);
    if let Some(b) = bowling {
        let near = figures.len() - 2;
        for (k, who, turns) in [
            (bowler_of(m.delivery), Crosses::Bowler, !b.within),
            (near, Crosses::Umpire, true),
            (near + 1, Crosses::NonStriker, true),
        ] {
            people::crossing(&mut figures[k], who, m.delivery, &b.across, turns);
        }
        // Nobody jogging across behind the bowler's stumps gets in front of the
        // binoculars.
        if b.zoomed > 0.5 {
            let bowler = bowler_of(m.delivery);
            for (k, f) in figures[..near].iter_mut().enumerate() {
                if k != bowler && f.feet.z > End::Bowler.z() && f.feet.x.abs() < 4.0 {
                    f.feet.y = -10.0;
                }
            }
        }
        if b.within {
            people::bowler_within(&mut figures[bowler_of(m.delivery)], m.delivery, m.t);
        }
    }
    // The non-striker comes last.
    let partner = figures.last().map_or(Vec3::ZERO, people::overhead);
    let mut models = Vec::new();
    instances.extend(people::carried(&figures, Some(0), &mut models));
    let mut striker = if m.first_person {
        people::batter_within(m.batters[0], &m.stance, &pose, &body)
    } else {
        people::batter(
            m.batters[0],
            &m.stance,
            &pose,
            &people::stepping(&m.stance, &body, loose(m)),
        )
    };
    if !m.first_person
        && let Some((played, _)) = off_the_bat(m)
    {
        people::watches_the_shot(&mut striker, &mut pose, m.stance.hand, played, m.t);
    }
    // Running, the eyes are on the ball, not on what they carry.
    if m.first_person && running(m, &striker).is_some() {
        crowd::front_rows(&mood, &mut instances);
        return Scene {
            instances,
            veils,
            figures,
            models,
            env: None,
            seconds,
            ball: at,
            partner,
        };
    }
    let mut gloves = None;
    if let Some((run, since)) = running(m, &striker) {
        // One hand comes off the bat as they go.
        if let Some(carried) = people::bat_carried(&run) {
            pose = pose.toward(&carried, (since / LETS_GO).min(1.0));
            gloves = (since > LETS_GO).then(|| people::gloves_carrying(&run, &pose));
        }
        striker = run;
    }
    let striker = people::dressed(striker, m.sides.batting.strip());
    people::tied_hair(&mut instances, &striker);
    let gloves = gloves.unwrap_or_else(|| people::grip(&striker, &pose, m.stance.hand));
    instances.extend(bat(&pose));
    people::cuffs(&mut instances, &striker, &gloves);
    models.extend(gloves);
    figures.push(striker);
    crowd::front_rows(&mood, &mut instances);
    Scene {
        instances,
        veils,
        figures,
        models,
        env: None,
        seconds,
        ball: at,
        partner,
    }
}

/// Which of `d`'s field, and so of a scene's figures, bowls it.
fn bowler_of(d: &Delivery) -> usize {
    let bowls = |f: &game::fielding::Fielder| f.role == Role::Bowler;
    d.field.iter().position(bowls).unwrap_or(0)
}

/// The bowler at `m`, but at `t`, on their way to the side they bowl from.
fn bowler_at(m: &Moment, b: &Bowling, t: f32) -> Figure {
    let mut f = people::bowler(m.delivery, t);
    people::crossing(&mut f, Crosses::Bowler, m.delivery, &b.across, !b.within);
    f
}

/// What the bowler watches at `m`: the batter, then the ball they hit.
fn bowler_watches(m: &Moment) -> (Vec3, Focus) {
    match off_the_bat(m) {
        Some((_, since)) if since > AT_THE_BAT => (seen(m), Focus::Shot),
        _ => (Vec3::new(0.0, 0.5, 3.5), Focus::Bowler),
    }
}

/// A ball the player bowls, as `b` has it, with the spot it is meant for marked
/// on the pitch.
pub fn from_the_bowler(
    eyes: &mut Eyes,
    ground: &[Instance],
    m: &Moment,
    b: &Bowling,
    [dt, aspect, seconds]: [f32; 3],
) -> (View, Scene) {
    let mut s = scene_as(ground, m, seconds, Some(b));
    let since = off_the_bat(m).map_or(0.0, |(_, since)| since);
    // For less motion they stay where they bowled it from.
    let t = if m.still { m.t.min(0.0) } else { m.t };
    let standing = bowler_at(m, b, t);
    let mut f = if m.still {
        standing
    } else {
        s.figures[bowler_of(m.delivery)]
    };
    f.feet.y = 0.0;
    let eye = if b.within {
        people::bowlers_eyes(&f, t)
    } else {
        camera::over_the_shoulder(f.feet)
    };
    let (at, focus) = bowler_watches(m);
    // And look up all at once.
    let dt = if !m.still {
        dt
    } else if since == 0.0 || since > camera::AFTER_CUT {
        1.0
    } else {
        0.0
    };
    eyes.follow_from_the_far_end(eye, at, focus, dt);
    let wide = if b.within { 0.0 } else { b.widened * ROUND };
    let fov = camera::bowlers_fov(eye, wide.max(since / WIDENS), aspect);
    if let Some(spot) = b.spot {
        s.veils.extend(marked(spot, SPOT, MARK));
        if m.t < 0.0 && b.zoomed < 1.0 {
            s.veils.extend(pin(spot, SPOT, 1.0 - PIN_LESS * b.zoomed));
        }
    }
    if let Some(&(t, at)) = m.delivery.flight.bounces.first()
        && m.t > t
    {
        s.veils.extend(marked(Vec2::new(at.x, at.z), LANDED, 0.15));
    }
    let view = eyes.view_from_the_far_end(eye, aspect, fov);
    if b.within {
        return (view, s);
    }
    let much = 1.0 - camera::smooth(since / WIDENS);
    (camera::with_the_bowler(&view, f.feet, much, aspect), s)
}

/// The share of that widening that has the waiting bowler in the picture.
const ROUND: f32 = 0.5;
/// Seconds the picture takes to widen after a hit.
const WIDENS: f32 = 0.5;
/// The colours of the marks on the pitch: where a ball is meant to land, and
/// where it did.
const SPOT: [f32; 3] = [1.0, 0.72, 0.1];
const LANDED: [f32; 3] = [0.85, 0.06, 0.03];

/// How far past where a ball may be aimed the picture of the pitch goes.
const PAST_THE_AIMS: f32 = 0.6;
/// Half the width of the stumps.
const STUMPS: f32 = 0.115;

/// What a ball that lands on each length is painted.
fn paint(length: Length) -> [f32; 3] {
    match length {
        Length::FullToss | Length::Full => [0.93, 0.6, 0.12],
        Length::Yorker => [0.84, 0.24, 0.16],
        Length::Good => [0.12, 0.6, 0.26],
        Length::Short => [0.14, 0.4, 0.8],
        Length::Bouncer => [0.5, 0.24, 0.72],
    }
}

/// Where `d` may be aimed, painted on the pitch by its lengths, `strong` 0 to
/// 1, with the line of the stumps lighter down the middle.
fn lengths(d: &Delivery, strong: f32) -> Vec<Veil> {
    let (across, [full, short]) = aims(d.bowler);
    let mut out = Vec::new();
    let mut flat = |[left, right]: [f32; 2], [far, near]: [f32; 2], color: [f32; 3], a: f32| {
        let at = |x: f32, z: f32| Vec3::new(x, 0.02, z);
        let [r, g, b] = color;
        for corners in [
            [at(left, far), at(left, near), at(right, near)],
            [at(left, far), at(right, near), at(right, far)],
        ] {
            out.push(Veil {
                corners,
                color: [r, g, b, a * strong],
            });
        }
    };
    for (length, from, to) in map::lengths(d.bowler, short) {
        let down = [from.max(full), to];
        if down[0] < to {
            flat([-across, across], down, paint(length), 0.42);
            // A line between one length and the next.
            flat([-across, across], [to - 0.05, to], [1.0; 3], 0.8);
        }
    }
    flat([-STUMPS, STUMPS], [full, short], [1.0; 3], 0.22);
    out
}

/// The words on the pitch as it is aimed at, and where each goes: the lengths
/// down the side the bowler comes in from, which nobody stands in front of, and
/// which side is which at its foot.
pub fn lengths_named(d: &Delivery, hand: Hand) -> Vec<(&'static str, &'static str, Vec3)> {
    let (across, [full, short]) = aims(d.bowler);
    let named = map::lengths(d.bowler, short).into_iter();
    let named = named.filter(|&(_, from, to)| to - from.max(full) > 0.5);
    let lane = d.action.lane();
    let class = if lane < 0.0 { "length left" } else { "length" };
    let mut out: Vec<_> = named
        .map(|(length, from, to)| {
            let at = Vec3::new(lane * (across + 0.06), 0.0, (from.max(full) + to) / 2.0);
            (class, map::short_name(length), at)
        })
        .collect();
    let off = -hand.side() * across * 0.62;
    let foot = |x: f32| Vec3::new(x, 0.0, short);
    out.push(("line", "Off", foot(off)));
    out.push(("line", "Leg", foot(-off)));
    out
}

/// What the way a ball is meant to go is drawn in.
const STRAIGHT: [f32; 3] = [1.0, 1.0, 1.0];
const GOES: [f32; 3] = [1.0, 0.95, 0.25];
/// How strong it is off the pitch, and at the far end, where it has faded: it
/// is a hint, and where the ball lands is what is picked.
const NEAR: f32 = 0.5;
const FAR: f32 = 0.32;
/// From how far down the pitch of where it lands it is drawn, in metres.
const COMES_FROM: f32 = 7.0;

/// The way a ball is meant to go, as `eye` sees it, `strong` 0 to 1: down to
/// where it lands if it only swings, and off it as an arrow to the stumps,
/// beside a fainter line for one that came `straight` on if it turns.
fn course([goes, straight]: &[Flight; 2], eye: Vec3, strong: f32) -> Vec<Veil> {
    const PIECES: usize = 14;
    let mut out = Vec::new();
    let Some(&(lands, spot)) = goes.bounces.first() else {
        return out;
    };
    // Square to the way from `a` to `b`, and to the eye.
    let square = |a: Vec3, b: Vec3| (b - a).cross(a - eye).normalize_or(Vec3::X);
    let mut line = |f: &Flight, [from, to]: [f32; 2], wide: f32, color: [f32; 3], a: [f32; 2]| {
        let at = |k: usize| f.at(from + (to - from) * k as f32 / PIECES as f32);
        for k in 0..PIECES {
            let (p, q) = (at(k), at(k + 1));
            let side = square(p, q) * wide / 2.0;
            let u = k as f32 / (PIECES - 1) as f32;
            let [r, g, b] = color;
            let color = [r, g, b, (a[0] + (a[1] - a[0]) * u) * strong];
            for corners in [
                [p - side, p + side, q - side],
                [q - side, q + side, p + side],
            ] {
                out.push(Veil { corners, color });
            }
        }
    };
    // Clear of the mark at either side, so as not to cover it: it rises off the
    // far one.
    let clear = MARK * LONG;
    let leaves = goes.crossing(spot.z - clear / 2.0, lands).unwrap_or(lands);
    // On past the stumps for one that lands near them.
    let ends = |f: &Flight| {
        let past = (spot.z - 2.5).min(0.0);
        f.crossing(past, lands)
            .unwrap_or(f.time(f.samples.len() - 1))
    };
    let apart = goes.at(ends(goes)).distance(straight.at(ends(straight)));
    if apart > 0.03 {
        line(
            straight,
            [leaves, ends(straight)],
            0.018,
            STRAIGHT,
            [0.35, 0.08],
        );
    } else {
        // What it does is all in the air.
        let from = goes.crossing(spot.z + COMES_FROM, 0.0).unwrap_or(0.0);
        let gets_there = goes.crossing(spot.z + clear, 0.0).unwrap_or(lands);
        line(goes, [from, gets_there], 0.025, GOES, [0.0, NEAR]);
    }
    let (end, head) = (ends(goes), 0.14);
    let tip = goes.at(end);
    line(goes, [leaves, end], 0.03, GOES, [NEAR, FAR]);
    let was = goes.at(end - 0.03);
    let side = square(was, tip);
    // On from the end, as it looks from there and not as far as it is.
    let on = side.cross(eye - tip).normalize_or(Vec3::Y);
    let on = if on.dot(tip - was) < 0.0 { -on } else { on };
    let [r, g, b] = GOES;
    out.push(Veil {
        corners: [
            tip - side * head * 0.6,
            tip + side * head * 0.6,
            tip + on * head,
        ],
        color: [r, g, b, FAR * strong],
    });
    // Nearer, and so much smaller, it looks the same and is in front of the
    // batter.
    for corner in out.iter_mut().flat_map(|v| &mut v.corners) {
        *corner = eye.lerp(*corner, 0.85);
    }
    out
}

/// How much smaller the pin is with the pitch seen near.
const PIN_LESS: f32 = 1.0;

/// A pin over `spot`, `size` times its own, for it to be seen from the far end
/// of a run-up.
fn pin(spot: Vec2, [r, g, b]: [f32; 3], size: f32) -> [Veil; 2] {
    let foot = Vec3::new(spot.x, 0.05, spot.y);
    let top = foot + Vec3::Y * 0.75 * size;
    let neck = foot + Vec3::Y * 0.55 * size;
    [-1.0, 1.0].map(|side| Veil {
        corners: if side < 0.0 {
            [foot, top + Vec3::X * 0.17 * size, neck]
        } else {
            [foot, neck, top - Vec3::X * 0.17 * size]
        },
        color: [r, g, b, 0.9],
    })
}

/// How far across the mark is for where a ball is meant to land, from its
/// middle, and how much longer a mark is than it is wide.
const MARK: f32 = 0.3;
const LONG: f32 = 2.2;

/// A spot on the pitch at `spot`, (x, z), with a white rim, long down the pitch
/// to look round from the bowler's end.
fn marked(spot: Vec2, [r, g, b]: [f32; 3], radius: f32) -> Vec<Veil> {
    const SIDES: usize = 24;
    let at = |k: usize, far: f32| {
        let a = std::f32::consts::TAU * k as f32 / SIDES as f32;
        let off = Vec2::new(a.cos(), a.sin() * LONG) * far;
        Vec3::new(spot.x + off.x, 0.03, spot.y + off.y)
    };
    let middle = Vec3::new(spot.x, 0.03, spot.y);
    let within = radius * 0.82;
    (0..SIDES)
        .flat_map(|k| {
            let [a, c] = [at(k, radius), at(k + 1, radius)];
            let [d, e] = [at(k, within), at(k + 1, within)];
            let (rim, fill) = ([1.0; 3], [r, g, b]);
            [([a, c, d], rim), ([d, e, c], rim), ([d, e, middle], fill)]
        })
        .map(|(corners, [r, g, b])| Veil {
            corners,
            color: [r, g, b, 0.95],
        })
        .collect()
}

/// Seconds a batter setting off keeps both hands on the bat.
const LETS_GO: f32 = 0.3;

/// The striker at `m` if they are running, having set off from `was`, and for
/// how long.
fn running(m: &Moment, was: &Figure) -> Option<(Figure, f32)> {
    let played = m.played?;
    let run = people::striker_running(m.batters[0], played, m.t, was)?;
    Some((run, m.t - played.legs.first()?.start))
}

/// How many times its size a hit ball is drawn, and the seconds off the bat
/// it takes to get there.
const HIT_SIZE: f32 = 1.5;
const GROWS_IN: f32 = 0.2;

/// Where to draw a ball `size` times its size that is at `at`: no lower than
/// lying on the turf.
fn resting(at: Vec3, size: f32) -> Vec3 {
    at.with_y(at.y.max(crate::kit::BALL_DRAWN * size + TURF))
}

/// How far the turf, and the pitch on it, stand proud of the ground plane.
const TURF: f32 = 0.01;
/// How long a streak a hit ball leaves, in seconds of its flight.
const HIT_STREAK: f32 = 0.16;

/// The blur behind a moving ball.
#[derive(Copy, Clone, Debug)]
struct Streak {
    /// In seconds of its flight.
    long: f32,
    /// Against the ball's own width.
    wide: f32,
    color: [f32; 4],
}

impl Streak {
    /// Brief motion blur in the colour of the leather.
    const BOWLED: Streak = Streak {
        long: 0.026,
        wide: 1.0,
        color: [0.78, 0.105, 0.052, 0.32],
    };
}

/// Two crossed ribbons keep `streak` visible from either side, following
/// bounces and deflections.
fn trail(at: impl Fn(f32) -> Vec3, t: f32, velocity: Vec3, streak: Streak) -> Vec<Veil> {
    const PIECES: usize = 5;
    let strength = ((velocity.length() - 10.0) / 15.0).clamp(0., 1.);
    if t <= 0. || strength == 0. {
        return Vec::new();
    }
    let dir = velocity.normalize();
    let right = dir.any_orthonormal_vector();
    let mut blur = Vec::with_capacity(4 * PIECES);
    let mut start = at(t);
    for i in 0..PIECES {
        let u = i as f32 / PIECES as f32;
        let v = (i + 1) as f32 / PIECES as f32;
        let end = at(t - v * t.min(streak.long));
        let [r, g, b, a] = streak.color;
        let color = [r, g, b, a * strength * (1. - u)];
        let radius = game::ball::RADIUS * streak.wide;
        for axis in [right, dir.cross(right)] {
            let a = axis * radius * (1. - 0.55 * u);
            let b = axis * radius * (1. - 0.55 * v);
            blur.push(Veil {
                corners: [start - a, start + a, end - b],
                color,
            });
            blur.push(Veil {
                corners: [end - b, end + b, start + a],
                color,
            });
        }
        start = end;
    }
    blur
}

/// From this long before release, the eyes leave the bowler's head for the
/// hand that holds the ball.
const TO_THE_HAND: f32 = 0.45;
/// Stay on the point of contact for a beat before following the shot.
const AT_THE_BAT: f32 = 0.05;

/// Where the ball is at `m`, once bowled.
fn seen(m: &Moment) -> Vec3 {
    let path = m.played.map_or(&m.delivery.flight, |p| &p.path);
    m.played
        .and_then(|p| people::held(p, m.t))
        .unwrap_or_else(|| path.at(m.t))
}

/// The ball at `m` if it has been hit, and how many seconds ago.
fn off_the_bat<'a>(m: &Moment<'a>) -> Option<(&'a Played, f32)> {
    let played = m.played?;
    let since = m.t - played.bat?;
    (since >= 0.0).then_some((played, since))
}

/// What the batter watches, from the run-up through the shot.
pub fn watching(m: &Moment) -> (Vec3, Focus) {
    if m.t < 0.0 {
        let hand = people::ball_in_hand(m.delivery, m.t);
        let head = figure::joint(&people::bowler(m.delivery, m.t), Joint::Head)
            .map_or(hand, |a| a.translation.into());
        let to_hand = ((m.t + TO_THE_HAND) / TO_THE_HAND).clamp(0.0, 1.0);
        return (head.lerp(hand, to_hand), Focus::Bowler);
    }
    if let Some(p) = m.played
        && let Some(bat) = p.bat
        && m.t >= bat
    {
        if m.t < bat + AT_THE_BAT {
            return (m.delivery.flight.at(bat), Focus::Delivery);
        }
        return (seen(m), Focus::Shot);
    }
    let path = m.played.map_or(&m.delivery.flight, |p| &p.path);
    let ball = path.at(m.t);
    // Once it has gone by untouched, the head comes back up to the bowler's end.
    let eye = m.stance.eyes();
    if ball.z < eye.z + 0.3 {
        (Vec3::new(eye.x, 1.0, 14.0), Focus::Bowler)
    } else {
        (ball, Focus::Delivery)
    }
}

/// Seconds a foot in the air takes to come down as a stroke begins.
const PLANTS: f32 = 0.12;

/// How free the batter's feet are to step at `m`, 1 to 0: they are planted
/// once the ball is played, or gone by.
fn loose(m: &Moment) -> f32 {
    let left = || m.delivery.flight.crossing(-0.3, 0.0);
    let planted = match (m.played, m.shot) {
        (_, Some((shot, _))) => Some(shot.pressed),
        (Some(_), None) => left(),
        (None, None) => None,
    };
    planted.map_or(1.0, |at| (1.0 - (m.t - at) / PLANTS).clamp(0.0, 1.0))
}

/// The end the striker is running to at `m`, if they are between the wickets.
fn running_to(m: &Moment) -> Option<End> {
    let played = m.played?;
    if people::over_the_rope(played).is_some_and(|over| m.t > over) {
        return None;
    }
    let legs = &played.legs;
    let k = legs.iter().position(|l| (l.start..l.end).contains(&m.t))?;
    Some([End::Bowler, End::Striker][k % 2])
}

/// The nearest the stumps they run to are looked at from, so that the head
/// does not drop and turn aside to them over the last strides.
const STUMPS_FROM: f32 = 6.0;

/// Where a batter whose eyes are at `eye` looks as they run to `end`: at the
/// ball if it is ahead or to the side, and if it is behind them at the stumps
/// they run to.
fn looks_running(eye: Vec3, ball: Vec3, end: End) -> Vec3 {
    let ahead = match end {
        End::Bowler => 1.0,
        End::Striker => -1.0,
    };
    if (ball.z - eye.z) * ahead >= 0.0 {
        return ball;
    }
    let far = ((end.z() - eye.z) * ahead).max(STUMPS_FROM);
    Vec3::new(0.0, STUMP_HEIGHT, eye.z + far * ahead)
}

/// Turns `eyes` to what they watch at `m`, `dt` seconds on.
pub fn track(eyes: &mut Eyes, m: &Moment, dt: f32) {
    let (at, focus) = watching(m);
    let eye = m.stance.eyes() + head_moved(m);
    let set_off = m
        .played
        .and_then(|p| p.legs.first())
        .is_some_and(|l| m.t >= l.start);
    let (at, focus) = match running_to(m) {
        Some(end) => (looks_running(eye, at, end), Focus::Run(end)),
        None if set_off => (at, Focus::Ran),
        None => (at, focus),
    };
    eyes.follow(eye, at, focus, dt);
}

/// The bat and the batter's body at `m`, as the batter sees them if `within`.
fn swung(m: &Moment, within: bool) -> (BatPose, Body) {
    let mut met = m
        .played
        .and_then(|p| p.stroked)
        .and_then(|s| s.hit)
        .map(|h| (h.point, h.at));
    let mut shot = m.shot;
    if let (Some((s, stroke)), Some(told)) = (&mut shot, m.told) {
        // In practice, with no ball to wait for, it is down at once: the
        // phone's has been already.
        let takes = match m.played {
            Some(_) => shot::lead(*stroke),
            None => shot::QUICKEST,
        };
        let point = m.stance.place(swing::sweet(*stroke));
        met = met.or(Some((point, s.pressed + takes)));
        s.pressed = told;
    }
    let play = if within {
        swing::play_within
    } else {
        swing::play
    };
    play(&m.stance, shot, met, m.backlift, m.t)
}

/// How far the batter's head has moved from the stance at `m`: the eye
/// goes with it, down the pitch and back on a run.
pub fn head_moved(m: &Moment) -> Vec3 {
    let (pose, body) = swung(m, true);
    let moved = people::head_moved(&m.stance, &pose, &body);
    let was = people::batter_within(m.batters[0], &m.stance, &pose, &body);
    let Some((run, since)) = running(m, &was) else {
        return in_the_swing(m, &pose, moved);
    };
    // Level, as one who runs sees it, and not as the head bobs.
    let up = (since / LETS_GO).min(1.0);
    in_the_swing(m, &pose, moved) * (1.0 - up) + (run.feet - was.feet)
}

/// `moved`, and out of the way of the hands and the bat.
fn in_the_swing(m: &Moment, pose: &BatPose, moved: Vec3) -> Vec3 {
    // Look around the gloves as the hands rise in a drive's follow-through.
    let Some(bat) = m.played.and_then(|p| p.bat) else {
        return moved;
    };
    let lean = match m.shot.map(|(_, stroke)| stroke) {
        Some(Stroke::StraightDrive | Stroke::OnDrive | Stroke::Flick) => Vec3::X,
        Some(Stroke::OffDrive | Stroke::CoverDrive) => Vec3::NEG_X,
        Some(Stroke::SquareDrive) => Vec3::NEG_Z,
        _ => return moved,
    };
    let rise = (pose.grip.y - (m.stance.eyes().y + moved.y) + 0.45) / 0.35;
    let u = rise.min((m.t - bat - AT_THE_BAT) / 0.2).clamp(0.0, 1.0);
    moved + m.stance.hand.mirror(lean) * (0.16 * u * u * (3.0 - 2.0 * u))
}

/// The session's frame at `now`, `dt` seconds after the last.
pub fn build(
    session: &mut Session,
    ground: &[Instance],
    now: f64,
    dt: f32,
    aspect: f32,
) -> (View, Scene) {
    let seconds = now as f32;
    let moment = |s: &Session, t: f32, first_person: bool| {
        (
            s.delivery.clone(),
            s.seen().cloned(),
            s.stance,
            s.stroke(),
            t,
            first_person,
        )
    };
    let batters = session.in_now().map(|(place, g)| Look {
        place,
        build: g.build,
    });
    match session.phase.clone() {
        Phase::Menu | Phase::Toss { .. } | Phase::Poses | Phase::Break | Phase::Over => {
            let delivery = &session.delivery;
            let m = Moment {
                delivery,
                played: None,
                stance: Stance::new(session.innings.hand()),
                shot: None,
                backlift: Backlift::Timed,
                told: None,
                t: -3.5 + (seconds % 1.0) * 0.0,
                first_person: false,
                sides: session.sides,
                batters,
                still: session.still,
            };
            (camera::orbit(seconds, aspect), scene(ground, &m, seconds))
        }
        Phase::NextBatter { .. } | Phase::Openers { .. } => {
            let m = Moment {
                delivery: &session.delivery,
                played: None,
                stance: Stance::new(session.innings.hand()),
                shot: None,
                backlift: Backlift::Timed,
                told: None,
                t: -3.5,
                first_person: false,
                sides: session.sides,
                batters,
                still: session.still,
            };
            (camera::behind(aspect), scene(ground, &m, seconds))
        }
        Phase::Practice { .. } => {
            let m = Moment {
                delivery: &session.delivery,
                played: None,
                stance: session.stance,
                shot: session.stroke(),
                backlift: session.backlift,
                told: session.told,
                t: session.ball_time(now),
                first_person: false,
                sides: session.sides,
                batters,
                still: session.still,
            };
            (camera::behind(aspect), scene(ground, &m, seconds))
        }
        Phase::Ball | Phase::Calibrate { .. } => {
            let (delivery, played, stance, shot, t, fp) = moment(
                session,
                session.ball_time(now),
                session.person == Person::First,
            );
            let m = Moment {
                delivery: &delivery,
                played: played.as_ref(),
                stance,
                shot,
                backlift: session.backlift,
                told: session.told,
                t,
                first_person: fp,
                sides: session.sides,
                batters,
                still: session.still,
            };
            let hit = off_the_bat(&m);
            let outside = Moment {
                first_person: false,
                ..m
            };
            // However they were out, bat or no bat.
            let given = m.played.filter(|_| !session.still);
            if let Some(view) = given.and_then(|p| camera::umpire(p, t, aspect)) {
                return (view, scene(ground, &outside, seconds));
            }
            if session.bowling() {
                let up = session.zoomed(t);
                let b = Bowling {
                    within: session.person == Person::First,
                    spot: (!session.choosing()).then_some(session.spell.mark),
                    across: session.spell.across,
                    zoomed: up,
                    widened: if session.still {
                        0.0
                    } else {
                        session.spell.widened()
                    },
                };
                let how = [dt, aspect, seconds];
                let eyes = &mut session.eyes;
                let (view, mut s) = from_the_bowler(eyes, ground, &outside, &b, how);
                if up == 0.0 {
                    return (view, s);
                }
                let (_, [_, short]) = aims(delivery.bowler);
                let near = short + PAST_THE_AIMS;
                let over = camera::through_binoculars(view.eye, near, session.clear, aspect);
                // Under the spot, which is marked already.
                s.veils.splice(0..0, lengths(&delivery, up));
                if !session.choosing() {
                    let meant = session.spell.meant(session.innings.hand());
                    s.veils.extend(course(&meant, view.eye, up));
                }
                return (camera::zoomed(&view, &over, up, aspect), s);
            }
            if session.person == Person::Third {
                return (
                    camera::from_behind(hit, seen(&m), session.still, aspect),
                    scene(ground, &outside, seconds),
                );
            }
            match hit {
                // For less motion the head stays down, then is up at once.
                Some((_, since)) if session.still => {
                    if since >= camera::AFTER_CUT {
                        track(&mut session.eyes, &m, 1.0);
                    }
                }
                _ => track(&mut session.eyes, &m, dt),
            }
            (
                session.eyes.view(&stance, head_moved(&m), aspect),
                scene(ground, &m, seconds),
            )
        }
        Phase::Replay { start, cuts } => {
            let r = (now - start) as f32;
            let (cut, t) =
                camera::at(&cuts, r).unwrap_or((cuts[cuts.len() - 1], cuts[cuts.len() - 1].to));
            let (delivery, played, _, shot, _, _) = moment(session, t, false);
            let (stance, backlift) = session.stood(t);
            let Some(p) = played.as_ref() else {
                return (camera::orbit(seconds, aspect), Scene::default());
            };
            let m = Moment {
                delivery: &delivery,
                played: Some(p),
                stance,
                shot,
                backlift,
                told: session.told,
                t,
                first_person: false,
                sides: session.sides,
                batters,
                still: session.still,
            };
            let mut s = scene(ground, &m, seconds);
            let mut env = stadium::environment();
            env.grade = Grade::lerp(
                &env.grade,
                &Grade::CINEMATIC,
                if cut.angle == Angle::Chase { 0.45 } else { 0.6 },
            );
            s.env = Some(env);
            (
                camera::replay(cut.angle, p, t, seen(&m), session.still, aspect),
                s,
            )
        }
    }
}

/// The ground, built once.
pub fn ground() -> Vec<Instance> {
    stadium::stadium()
}

#[cfg(test)]
mod tests {
    use super::*;
    use game::delivery::{Bowler, Delivery};
    use game::difficulty::Difficulty;
    use game::play::Outcome;
    use game::play::play;
    use game::rand::Rng;
    use game::shot::{self, Key};
    use game::stance::Hand;
    use game::umpire::Dismissal;

    use crate::session::{Input, Players};

    #[test]
    fn motion_blur_stays_on_the_flight_and_fades_towards_release() {
        let velocity = Vec3::NEG_Z * 30.;
        let at = |t: f32| velocity * t;
        assert!(trail(at, 0., velocity, Streak::BOWLED).is_empty());
        assert!(trail(at, 1., Vec3::ZERO, Streak::BOWLED).is_empty());

        let t = 0.01;
        let blur = trail(at, t, velocity, Streak::BOWLED);
        assert!(!blur.is_empty());
        let mut alpha = 1.;
        for piece in blur {
            assert!(piece.color[3] > 0. && piece.color[3] <= alpha);
            alpha = piece.color[3];
            for p in piece.corners {
                assert!((at(t).z..=0.).contains(&p.z));
                assert!(p.truncate().length() <= game::ball::RADIUS);
            }
        }
    }

    /// The ball as `s` draws it: its middle, and how far it reaches from it.
    fn drawn(s: &Scene) -> (Vec3, f32) {
        // After the two wickets' five pieces each.
        let m = s.instances[10].model;
        (m.w_axis.truncate(), m.x_axis.length() / 2.0)
    }

    #[test]
    fn a_hit_ball_lies_on_the_turf_and_keeps_its_size() {
        art::installed();
        let mut rolled = 0;
        for seed in 0..12 {
            let (live, s, _) = seen_live(seed + 40, Hand::Right, Some(0.02), false, false);
            let bat = s.played.as_ref().and_then(|p| p.bat);
            for (t, scene) in &live {
                let (at, reach) = drawn(scene);
                assert!(at.y - reach > 0.005, "{seed} at {t:.2}: sunk at {at}");
                rolled += u32::from(at.y - reach < 0.02);
                if bat.is_some_and(|b| *t > b + GROWS_IN) {
                    let full = crate::kit::BALL_DRAWN * HIT_SIZE;
                    assert!((reach - full).abs() < 1e-4, "{seed} at {t:.2}: {reach}");
                }
            }
        }
        assert!(rolled > 100, "{rolled}");
    }

    #[test]
    fn a_ball_that_beats_the_bat_ends_in_the_keeper_s_gloves() {
        art::installed();
        let mut taken = 0;
        for seed in 0..40 {
            for (bowler, hand) in [
                (Bowler::Pace, Hand::Right),
                (Bowler::Spin, Hand::Right),
                (Bowler::Pace, Hand::Left),
            ] {
                let rng = &mut Rng::new(seed);
                let d = Delivery::bowl(rng, Difficulty::Hard, bowler, hand);
                let p = play(&d, Stance::new(hand), None, Difficulty::Hard, rng);
                if p.pads.or(p.stumps).is_some() {
                    continue;
                }
                taken += 1;
                let ball = people::held(&p, p.dead + 0.5).expect("the keeper has it");
                let keeper = people::others(
                    &d,
                    Some(&p),
                    Sides::drawn(Default::default(), 0),
                    Look::OPENERS[1],
                    p.dead + 0.5,
                )[0];
                for j in [Joint::LeftHand, Joint::RightHand] {
                    let hand = Vec3::from(figure::joint(&keeper, j).unwrap().translation);
                    let gap = hand.distance(ball);
                    assert!(gap < 0.25, "{seed} {bowler:?}: {j:?} {gap} from {ball}");
                }
            }
        }
        assert!(taken > 30, "{taken}");
    }

    /// Degrees between where `eyes` look from the stance and `at`.
    fn off(eyes: &Eyes, m: &Moment, at: Vec3) -> f32 {
        let eye = m.stance.eyes() + head_moved(m);
        eyes.look.angle_between(at - eye).to_degrees()
    }

    #[test]
    fn the_view_follows_the_shot_only_after_contact() {
        art::installed();
        for (seed, hand, key, expected) in [
            (2, Hand::Right, Key::Right, Stroke::SquareCut),
            (4, Hand::Right, Key::Right, Stroke::StraightDrive),
            (0, Hand::Right, Key::Left, Stroke::Pull),
            (0, Hand::Left, Key::Left, Stroke::SquareCut),
            (38, Hand::Left, Key::Right, Stroke::Pull),
        ] {
            let mut rng = Rng::new(seed);
            let d = Delivery::bowl(&mut rng, Difficulty::Medium, Bowler::Pace, hand);
            let stance = Stance::new(hand);
            let (pressed, stroke) = shot::ideal(&d.flight, &stance).unwrap();
            assert_eq!(stroke, expected, "{seed} {hand:?}");
            let shot = Shot {
                how: game::shot::Manner::FULL,
                key,
                pressed,
                soft: false,
            };
            let p = play(&d, stance, Some(shot), Difficulty::Medium, &mut Rng::new(7));
            let bat = p.bat.unwrap();
            let mut m = Moment {
                delivery: &d,
                played: Some(&p),
                stance,
                shot: Some((shot, stroke)),
                backlift: Backlift::Timed,
                told: None,
                t: pressed,
                first_person: true,
                sides: Sides::drawn(Default::default(), 0),
                batters: Look::OPENERS,
                still: false,
            };
            let mut eyes = Eyes::new();
            let dt = 1.0 / 60.0;
            while m.t < bat + 0.8 {
                track(&mut eyes, &m, dt);
                if m.t < bat + AT_THE_BAT {
                    assert_ne!(watching(&m).1, Focus::Shot);
                } else if m.t > bat + 0.45 {
                    // Check the rendered view, including its limits on turning.
                    let view = eyes.view(&stance, head_moved(&m), 16.0 / 9.0);
                    let [x, y] = view.project(p.path.at(m.t), [1280, 720]).unwrap();
                    let off = (x - 640.0).hypot(y - 360.0);
                    assert!(off < 240.0, "{hand:?} {stroke:?} {off}");
                }
                m.t += dt;
            }
            let early = Shot {
                how: game::shot::Manner::FULL,
                pressed: -0.29,
                ..shot
            };
            let miss = play(&d, stance, Some(early), Difficulty::Medium, &mut rng);
            assert!(miss.bat.is_none());
            m.played = Some(&miss);
            m.shot = Some((early, miss.stroked.unwrap().stroke));
            assert_ne!(watching(&m).1, Focus::Shot);
        }
    }

    #[test]
    fn a_phone_s_bat_sets_off_when_told_and_meets_the_ball_when_judged() {
        let mut rng = Rng::new(3);
        let bowler = game::delivery::Bowler::Pace;
        let d = Delivery::bowl(&mut rng, Difficulty::Easy, bowler, Hand::Right);
        let stance = Stance::new(Hand::Right);
        let (pressed, _) = game::shot::ideal(&d.flight, &stance).expect("a ball to hit");
        let shot = Shot {
            key: game::shot::Key::Any,
            soft: false,
            how: game::shot::Manner::FULL,
            pressed,
        };
        let p = play(&d, stance, Some(shot), Difficulty::Easy, &mut rng);
        let hit = p.bat.expect("a hit");
        let grip = |told: Option<f32>, t: f32| {
            let m = Moment {
                delivery: &d,
                played: Some(&p),
                stance,
                shot: Some((shot, p.stroked.unwrap().stroke)),
                backlift: Backlift::Held(1.0),
                told,
                t,
                first_person: true,
                sides: Sides::drawn(Default::default(), 0),
                batters: Look::OPENERS,
                still: false,
            };
            swung(&m, true).0.grip
        };
        // Told of a little before the press is judged to be, or after.
        for told in [pressed - 0.03, pressed + 0.04] {
            let up = grip(Some(told), told);
            assert!(up.distance(grip(None, 0.0)) < 1e-3, "no jump at {told}");
            assert!(grip(Some(told), told + 0.034).distance(up) > 0.01, "{told}");
            assert!(grip(Some(told), hit).distance(grip(None, hit)) < 1e-3);
        }
    }

    #[test]
    fn the_eyes_watch_the_bowler_then_the_ball() {
        art::installed();
        for seed in 0..6 {
            let mut rng = Rng::new(seed);
            let bowler =
                [game::delivery::Bowler::Pace, game::delivery::Bowler::Spin][seed as usize % 2];
            let d = Delivery::bowl(&mut rng, Difficulty::Medium, bowler, Hand::Right);
            let stance = Stance::new(Hand::Right);
            let arrives = d
                .flight
                .crossing(stance.eyes().z + 0.6, 0.0)
                .expect("it comes");
            let mut eyes = Eyes::new();
            let dt = 1.0 / 60.0;
            let mut t = -3.0;
            while t < arrives {
                let m = Moment {
                    delivery: &d,
                    played: None,
                    stance,
                    shot: None,
                    backlift: Backlift::Timed,
                    told: None,
                    t,
                    first_person: true,
                    sides: Sides::drawn(Default::default(), 0),
                    batters: Look::OPENERS,
                    still: false,
                };
                track(&mut eyes, &m, dt);
                if (-1.2..-TO_THE_HAND).contains(&t) {
                    let head = figure::joint(&people::bowler(&d, t), Joint::Head)
                        .expect("a head")
                        .translation
                        .into();
                    let o = off(&eyes, &m, head);
                    assert!(o < 2.0, "{seed}: {o:.1}° off the bowler at {t:.2}");
                }
                // All the way in.
                if t > 0.08 {
                    let o = off(&eyes, &m, d.flight.at(t));
                    assert!(o < 1.0, "{seed}: {o:.1}° off the ball at {t:.2}");
                }
                t += dt;
            }
        }
    }

    const JOINTS: [Joint; 13] = [
        Joint::Head,
        Joint::Chest,
        Joint::Hips,
        Joint::LeftShoulder,
        Joint::RightShoulder,
        Joint::LeftElbow,
        Joint::RightElbow,
        Joint::LeftHand,
        Joint::RightHand,
        Joint::LeftKnee,
        Joint::RightKnee,
        Joint::LeftFoot,
        Joint::RightFoot,
    ];

    /// The furthest any joint is in `b` from where it is in `a`.
    fn moved(a: &Figure, b: &Figure) -> f32 {
        let at = |f, j| Vec3::from(figure::joint(f, j).unwrap().translation);
        JOINTS
            .iter()
            .map(|&j| at(a, j).distance(at(b, j)))
            .fold(0.0, f32::max)
    }

    /// The first ball from `seed` worth a replay, as it was seen live from
    /// just before release, a sixtieth of a second apart, and the session
    /// as its replay begins. It is pressed `off` from the best moment, if at
    /// all, by a batter who steps about first if they are `restless`.
    fn seen_live(
        seed: u64,
        hand: Hand,
        off: Option<f32>,
        restless: bool,
        second: bool,
    ) -> (Vec<(f32, Scene)>, Session, f64) {
        let mut s = Session::new(seed);
        s.person = Person::Third;
        for g in s.openers.as_flattened_mut() {
            g.hand = hand;
        }
        if second {
            // The second of two players bats, in the other side's colours.
            s.input(Input::Players(Players::Two), 0.0);
        }
        s.open(0.0);
        if second {
            let runs = s.innings.runs;
            s.innings.balls = s.innings.format.balls();
            s.next();
            s.input(Input::Go, 0.0);
            s.tick_on(0.0);
            assert_eq!(s.innings.target, Some(runs + 1));
        }
        let mut live = Vec::new();
        let (mut now, mut release) = (0.0, f64::NAN);
        let mut best = None;
        loop {
            now += 1.0 / 60.0;
            s.tick_on(now);
            if matches!(s.phase, Phase::Replay { .. }) {
                return (live, s, now);
            }
            assert_eq!(s.phase, Phase::Ball, "{seed}: nothing to replay");
            if s.release != release {
                release = s.release;
                live.clear();
                best = shot::ideal(&s.delivery.flight, &s.stance).map(|(at, _)| at);
            }
            let t = s.ball_time(now);
            if t < -0.5 {
                continue;
            }
            if restless && t < 0.2 && (t * 60.0) as i32 % 6 == 0 {
                s.input(Input::Nudge(if t < -0.1 { -1 } else { 1 }, 1), now);
            }
            if let (Some(best), Some(off)) = (best, off)
                && s.played.is_none()
                && t >= best + off
            {
                let key = [Key::Right, Key::Left][seed as usize % 2];
                s.input(Input::Shot { key, soft: false }, now);
            }
            live.push((t, build(&mut s, &[], now, 1.0 / 60.0, 1.0).1));
        }
    }

    #[test]
    fn a_replay_shows_what_was_seen_live() {
        art::installed();
        let mut kinds = std::collections::BTreeSet::new();
        for (seed, off, restless, second) in [
            // A cut, a pull, a square drive and an on drive.
            (4, Some(0.0), false, false),
            (18, Some(0.02), true, false),
            (16, Some(0.02), true, false),
            (17, Some(-0.05), true, true),
            // Caught, by the bowler and in the field.
            (2, Some(0.0), false, false),
            (12, Some(-0.3), false, true),
            // Missed, then left alone.
            (3, Some(0.12), false, false),
            (3, None, true, false),
            (8, None, true, false),
            (8, None, false, true),
        ] {
            let hand = [Hand::Right, Hand::Left][seed as usize / 2 % 2];
            let (live, mut s, now) = seen_live(seed, hand, off, restless, second);
            let p = s.played.clone().unwrap();
            kinds.insert(match p.outcome {
                Outcome::Out(Dismissal::Caught { .. }) => "caught",
                Outcome::Out(Dismissal::Bowled) => "bowled",
                Outcome::Out(_) => "lbw",
                _ => "boundary",
            });
            for (t, was) in live.iter().step_by(3) {
                // The replay, when it comes to `t`.
                let cut = camera::Cut {
                    angle: Angle::Broadcast,
                    from: *t,
                    to: t + 1.0,
                    speed: 1.0,
                };
                s.phase = Phase::Replay {
                    start: now,
                    cuts: vec![cut],
                };
                let is = build(&mut s, &[], now, 0.0, 1.0).1;
                let why = format!("{seed} {hand:?} {:?} at {t:.2}", p.outcome);
                assert_eq!(was.figures.len(), is.figures.len(), "{why}");
                for (k, (a, b)) in was.figures.iter().zip(&is.figures).enumerate() {
                    assert!(moved(a, b) < 1e-3, "{why}: {k} is {} off", moved(a, b));
                    assert_eq!(a.paint, b.paint, "{why}: {k} dressed otherwise");
                }
                // The ball, the stumps, the bat and the kit, each turned the
                // same way.
                assert_eq!(was.instances.len(), is.instances.len(), "{why}");
                for (k, (a, b)) in was.instances.iter().zip(&is.instances).enumerate() {
                    assert!(a.model.abs_diff_eq(b.model, 2e-3), "{why}: piece {k}");
                }
                for (a, b) in was.models.iter().zip(&is.models) {
                    assert!(a.at.distance(b.at) < 1e-3, "{why}: a glove");
                }
            }
        }
        assert_eq!(kinds.len(), 4, "{kinds:?}");
    }

    #[test]
    fn the_batters_view_is_never_cut_away_from_until_the_runs_are_done() {
        art::installed();
        let mut ran = 0;
        let mut most = [0.0f32; 2];
        for (seed, person) in (0..60).flat_map(|s| [(s, Person::First), (s, Person::Third)]) {
            let mut s = Session::new(seed);
            s.person = person;
            s.open(0.0);
            let Some((best, _)) = shot::ideal(&s.delivery.flight, &s.stance) else {
                continue;
            };
            let mut was: Option<View> = None;
            let mut now = s.release + f64::from(best) + 0.05;
            s.tick(now);
            let key = Key::Any;
            s.input(Input::Shot { key, soft: false }, now);
            // Mostly those that can be run on, and a few that carry.
            if seed % 10 != 0 && s.played.as_ref().is_none_or(|p| p.throw.is_none()) {
                continue;
            }
            while s.phase == Phase::Ball {
                let p = s.played.clone().unwrap();
                let t = s.ball_time(now);
                if t > p.dead {
                    break;
                }
                let view = build(&mut s, &[], now, 1.0 / 60.0, 1.6).0;
                if let Some(was) = was.filter(|_| p.bat.is_some_and(|b| t > b + 0.1)) {
                    let moved = was.eye.distance(view.eye);
                    let why = format!("{seed} {person:?} at {t:.2} of {:?}", p.outcome);
                    assert!(moved < 0.5, "{why}: jumps {moved}");
                    let way = |v: &View| -v.view.row(2).truncate();
                    let turned = way(&was).angle_between(way(&view)) * 60.0;
                    let thrown = p.throw.is_some_and(|w| t > w.released);
                    most[usize::from(thrown)] = most[usize::from(thrown)].max(turned);
                    assert!(turned < 9.0, "{why}: turns {turned} a second");
                    let home = Vec3::new(view.eye.x, 0.0, view.eye.z.clamp(0.0, 20.2));
                    assert!(view.eye.distance(home) < 9.0, "{why}: at {}", view.eye);
                }
                was = Some(view);
                now += 1.0 / 60.0;
                s.tick(now);
            }
            ran += usize::from(!s.played.is_none_or(|p| p.legs.is_empty()));
        }
        println!("turns at most {most:?} rad/s, before and after a throw");
        assert!(ran > 5, "{ran}");
    }

    #[test]
    fn the_batter_s_eyes_go_with_them_on_a_run_for_less_motion_too() {
        art::installed();
        for still in [false, true] {
            let mut ran = 0;
            for seed in 0..60 {
                if ran == 3 {
                    break;
                }
                let mut s = Session::new(seed);
                (s.person, s.still) = (Person::First, still);
                s.open(0.0);
                let Some((best, _)) = shot::ideal(&s.delivery.flight, &s.stance) else {
                    continue;
                };
                let mut now = s.release + f64::from(best) + 0.05;
                s.tick(now);
                let key = Key::Any;
                s.input(Input::Shot { key, soft: false }, now);
                while s.phase == Phase::Ball {
                    let t = s.ball_time(now);
                    let Some(p) = s.played.as_ref().filter(|p| t < p.dead) else {
                        break;
                    };
                    let going = p
                        .legs
                        .first()
                        .filter(|_| people::over_the_rope(p).is_none());
                    if going.is_some_and(|l| (l.end - 0.1..l.end).contains(&t)) {
                        let z = build(&mut s, &[], now, 1.0 / 60.0, 1.6).0.eye.z;
                        assert!(z > 15.0, "{seed} still {still}: in, with the eyes at {z}");
                        ran += 1;
                        break;
                    }
                    now += 1.0 / 60.0;
                    s.tick(now);
                }
            }
            assert_eq!(ran, 3, "runs, still {still}");
        }
    }

    /// Frames seen on a run away from the striker's end and on one back to it,
    /// with the ball ahead and behind, over the balls of `seeds`.
    fn looks_while_running(seeds: std::ops::Range<u64>) -> [[usize; 2]; 2] {
        let mut frames = [[0; 2]; 2];
        for seed in seeds {
            let mut s = Session::new(seed);
            s.person = Person::First;
            s.open(0.0);
            let Some((best, _)) = shot::ideal(&s.delivery.flight, &s.stance) else {
                continue;
            };
            let mut now = s.release + f64::from(best) + 0.05;
            s.tick(now);
            let key = Key::Any;
            s.input(Input::Shot { key, soft: false }, now);
            let Some(hit) = s.played.as_ref().and_then(|p| p.bat) else {
                continue;
            };
            // How long they have been on this leg with the ball behind.
            let (mut leg, mut on, mut behind) = (0, 0.0, 0.0);
            while s.phase == Phase::Ball && s.ball_time(now) < s.played.as_ref().unwrap().dead {
                // Called whatever the other batter says, for more to look at.
                if s.ball_time(now) > hit + 0.3 && s.running(now).is_some_and(|r| r.ready) {
                    s.input(Input::Run, now);
                    s.input(Input::Run, now);
                }
                let view = build(&mut s, &[], now, 1.0 / 60.0, 1.6).0;
                let p = s.played.clone().unwrap();
                let t = s.ball_time(now);
                now += 1.0 / 60.0;
                s.tick(now);
                // They pull up as it goes for a boundary.
                if people::over_the_rope(&p).is_some_and(|over| t > over) {
                    continue;
                }
                let Some(k) = p.legs.iter().position(|l| (l.start..l.end).contains(&t)) else {
                    continue;
                };
                if k + 1 != leg {
                    (leg, on, behind) = (k + 1, 0.0, 0.0);
                }
                on += 1.0 / 60.0;
                let ahead = if k % 2 == 0 { 1.0 } else { -1.0 };
                let ball = people::held(&p, t).unwrap_or_else(|| p.path.at(t));
                let away = (ball.z - view.eye.z) * ahead < 0.0;
                behind = if away { behind + 1.0 / 60.0 } else { 0.0 };
                let look = -view.view.row(2).truncate();
                let why = format!("{seed} run {} at {t:.2}: {look}", k + 1);
                // Once they have had time to turn round. The head is a little
                // behind a ball they run past.
                if on > 0.8 {
                    assert!(look.z * ahead > -0.1, "{why}: looks back");
                    frames[k % 2][usize::from(away)] += 1;
                }
                if behind > 0.9 {
                    assert!(look.z * ahead > 0.95, "{why}: not at the stumps");
                }
            }
        }
        frames
    }

    #[test]
    fn a_running_batter_never_looks_back_and_looks_to_the_stumps_if_the_ball_is_behind() {
        art::installed();
        let seen = std::thread::scope(|on| {
            let parts = [0, 12, 24, 36].map(|k| on.spawn(move || looks_while_running(k..k + 12)));
            parts.map(|p| p.join().unwrap())
        });
        for (run, way) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let n: usize = seen.iter().map(|f| f[run][way]).sum();
            assert!(n > 60, "run {run}, ball {way}: {n} frames");
        }
    }

    #[test]
    fn nobody_jumps_and_nor_does_the_ball() {
        art::installed();
        for (seed, off) in [
            (4, Some(0.0)),
            (5, Some(0.0)),
            (2, Some(0.0)),
            (12, Some(-0.3)),
            (3, None),
            (8, None),
        ] {
            let (live, s, _) = seen_live(seed, Hand::Right, off, false, false);
            let p = s.played.unwrap();
            for w in live.windows(2) {
                let [(_, a), (t, b)] = w else { unreachable!() };
                let why = format!("{seed} {:?} at {t:.2}", p.outcome);
                // All but the batter, whose bat arm may be far quicker.
                let n = a.figures.len() - 1;
                for (k, (a, b)) in a.figures[..n].iter().zip(&b.figures).enumerate() {
                    assert!(moved(a, b) < 0.5, "{why}: {k} jumps {}", moved(a, b));
                }
                let [a, b] = [a, b].map(|s| drawn(s).0);
                assert!(a.distance(b) < 0.9, "{why}: the ball jumps {a} to {b}");
            }
        }
    }
}
