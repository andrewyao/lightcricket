//! One frame: what the session shows at a moment, and from where.

use glam::Vec3;
use lightrender::figure::{self, Figure, Joint};
use lightrender::scene::along;
use lightrender::{Grade, Instance, Material, SceneDraw, Shape, View};

use game::delivery::Delivery;
use game::play::Played;
use game::shot::{Shot, Stroke};
use game::stance::Stance;

use crate::camera::{self, Angle, Eyes, Focus};
use crate::kit::{ball, bat, wicket};
use crate::nation::Sides;
use crate::people;
use crate::session::{Phase, Session};
use crate::stadium;
use crate::swing;

/// What a frame draws, owned.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub instances: Vec<Instance>,
    pub figures: Vec<Figure>,
    pub env: Option<lightrender::Environment>,
    pub seconds: f32,
}

impl Scene {
    pub fn draw(&self) -> SceneDraw<'_> {
        SceneDraw {
            instances: &self.instances,
            models: &[],
            figures: &self.figures,
            wedges: &[],
            veils: &[],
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
    /// Seconds from release.
    pub t: f32,
    /// Seen through the batter's eyes: no batter drawn.
    pub first_person: bool,
    pub sides: Sides,
}

/// Everything at `m`, the ground included.
pub fn scene(ground: &[Instance], m: &Moment, seconds: f32) -> Scene {
    let mut instances = ground.to_vec();
    let broken = m
        .played
        .and_then(|p| p.stumps)
        .filter(|&s| m.t >= s)
        .map(|s| {
            let x = m.played.map_or(0.0, |p| p.path.at(s).x);
            (m.t - s, x)
        });
    instances.extend(wicket(0.0, broken));
    let path = m.played.map_or(&m.delivery.flight, |p| &p.path);
    let ball_at = if m.t < 0.0 {
        people::ball_in_hand(m.delivery.bowler, m.t)
    } else {
        m.played
            .and_then(|p| people::held(p, m.t))
            .unwrap_or_else(|| path.at(m.t))
    };
    instances.push(ball(ball_at));
    let flying = m.t > 0.0 && m.played.and_then(|p| people::held(p, m.t)).is_none();
    if flying {
        instances.extend(trail(|t| path.at(t), m.t));
    }
    let met = m
        .played
        .and_then(|p| p.stroked)
        .and_then(|s| s.hit)
        .map(|h| (h.point, h.at));
    let (pose, body) = swing::play(&m.stance, m.shot, met, m.t);
    instances.extend(bat(&pose, true));

    let field = m.delivery.field;
    let mut figures = people::others(&field, m.delivery.bowler, m.played, m.sides, m.t);
    instances.extend(people::carried(&figures, Some(0)));
    let striker = people::dressed(
        people::batter(&m.stance, &pose, &body),
        m.sides.batting.strip(),
    );
    people::cuffs(&mut instances, &striker, &pose, m.first_person);
    if !m.first_person {
        let side = m.stance.hand.side();
        people::batting_kit(
            &mut instances,
            &striker,
            side * body.hips,
            side * std::f32::consts::FRAC_PI_2,
        );
        figures.push(striker);
    }
    Scene {
        instances,
        figures,
        env: None,
        seconds,
    }
}

/// How long a streak a fast ball leaves behind it, and in how many pieces.
const TRAIL: f32 = 0.07;
const TRAIL_PIECES: usize = 7;

/// A fading streak behind a ball moving fast, along where it has just
/// been: thick by the ball, thin at its tail.
fn trail(at: impl Fn(f32) -> Vec3, t: f32) -> Vec<Instance> {
    let step = TRAIL / TRAIL_PIECES as f32;
    let speed = at(t).distance(at(t - step)) / step;
    let strength = ((speed - 10.0) / 15.0).clamp(0.0, 1.0);
    if strength <= 0.0 {
        return Vec::new();
    }
    (0..TRAIL_PIECES)
        .filter_map(|k| {
            let (a, b) = (t - step * k as f32, t - step * (k + 1) as f32);
            if b < 0.0 {
                return None;
            }
            let fade = 1.0 - k as f32 / TRAIL_PIECES as f32;
            Some(along(
                Shape::Cylinder,
                at(b),
                at(a),
                0.05 * fade * strength,
                [0.7, 0.7, 0.66],
                Material::Glow,
            ))
        })
        .collect()
}

/// From this long before release, the eyes leave the bowler's head for the
/// hand that holds the ball.
const TO_THE_HAND: f32 = 0.45;
/// Stay on the point of contact for a beat before following the shot.
const AT_THE_BAT: f32 = 0.05;

/// What the batter watches, from the run-up through the shot.
pub fn watching(m: &Moment) -> (Vec3, Focus) {
    let kind = m.delivery.bowler;
    if m.t < 0.0 {
        let hand = people::ball_in_hand(kind, m.t);
        let head = figure::joint(&people::bowler(kind, m.t), Joint::Head)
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
        let ball = people::held(p, m.t).unwrap_or_else(|| p.path.at(m.t));
        return (ball, Focus::Shot);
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

/// Turns `eyes` to what they watch at `m`, `dt` seconds on.
pub fn track(eyes: &mut Eyes, m: &Moment, dt: f32) {
    let (at, focus) = watching(m);
    eyes.follow(m.stance.eyes() + head_moved(m), at, focus, dt);
}

/// How far the batter's head has moved from the stance at `m`: the eye
/// goes with it.
pub fn head_moved(m: &Moment) -> Vec3 {
    let met = m
        .played
        .and_then(|p| p.stroked)
        .and_then(|s| s.hit)
        .map(|h| (h.point, h.at));
    let (pose, body) = swing::play(&m.stance, m.shot, met, m.t);
    let moved = people::head_moved(&m.stance, &pose, &body);
    // Look around the gloves as the hands rise in a drive's follow-through.
    let Some(bat) = m.played.and_then(|p| p.bat) else {
        return moved;
    };
    let lean = match m.shot.map(|(_, stroke)| stroke) {
        Some(Stroke::StraightDrive | Stroke::OnDrive) => Vec3::X,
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
            s.played.clone(),
            s.stance,
            s.stroke(),
            t,
            first_person,
        )
    };
    match session.phase.clone() {
        Phase::Menu | Phase::Over => {
            let delivery = &session.delivery;
            let m = Moment {
                delivery,
                played: None,
                stance: Stance::new(session.hand),
                shot: None,
                t: -3.5 + (seconds % 1.0) * 0.0,
                first_person: false,
                sides: session.sides,
            };
            (camera::orbit(seconds, aspect), scene(ground, &m, seconds))
        }
        Phase::Ball => {
            let (delivery, played, stance, shot, t, fp) =
                moment(session, session.ball_time(now), true);
            let m = Moment {
                delivery: &delivery,
                played: played.as_ref(),
                stance,
                shot,
                t,
                first_person: fp,
                sides: session.sides,
            };
            track(&mut session.eyes, &m, dt);
            (
                session.eyes.view(&stance, head_moved(&m), aspect),
                scene(ground, &m, seconds),
            )
        }
        Phase::Replay { start, cuts } => {
            let r = (now - start) as f32;
            let (cut, t) =
                camera::at(&cuts, r).unwrap_or((cuts[cuts.len() - 1], cuts[cuts.len() - 1].to));
            let (delivery, played, stance, shot, _, _) = moment(session, t, false);
            let Some(p) = played.as_ref() else {
                return (camera::orbit(seconds, aspect), Scene::default());
            };
            let m = Moment {
                delivery: &delivery,
                played: Some(p),
                stance,
                shot,
                t,
                first_person: false,
                sides: session.sides,
            };
            let mut s = scene(ground, &m, seconds);
            let mut env = stadium::environment();
            env.grade = Grade::lerp(
                &env.grade,
                &Grade::CINEMATIC,
                if cut.angle == Angle::Chase { 0.45 } else { 0.6 },
            );
            s.env = Some(env);
            (camera::replay(cut.angle, p, t, aspect), s)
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
    use game::play::play;
    use game::rand::Rng;
    use game::shot::{self, Key};
    use game::stance::Hand;

    /// Degrees between where `eyes` look from the stance and `at`.
    fn off(eyes: &Eyes, m: &Moment, at: Vec3) -> f32 {
        let eye = m.stance.eyes() + head_moved(m);
        eyes.look.angle_between(at - eye).to_degrees()
    }

    #[test]
    fn the_view_follows_the_shot_only_after_contact() {
        art::installed();
        for (seed, hand, key, expected) in [
            (0, Hand::Right, Key::Right, Stroke::SquareCut),
            (4, Hand::Right, Key::Right, Stroke::StraightDrive),
            (76, Hand::Right, Key::Left, Stroke::Pull),
            (0, Hand::Left, Key::Left, Stroke::SquareCut),
            (47, Hand::Left, Key::Right, Stroke::Pull),
        ] {
            let mut rng = Rng::new(seed);
            let d = Delivery::bowl(&mut rng, Difficulty::Medium, Bowler::Pace, hand);
            let stance = Stance::new(hand);
            let (pressed, stroke) = shot::ideal(&d.flight, &stance).unwrap();
            assert_eq!(stroke, expected);
            let shot = Shot {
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
                t: pressed,
                first_person: true,
                sides: Sides::drawn(Default::default(), 0),
            };
            let mut eyes = Eyes::new();
            let dt = 1.0 / 60.0;
            while m.t < bat + 0.8 {
                track(&mut eyes, &m, dt);
                if m.t < bat + AT_THE_BAT {
                    assert_ne!(watching(&m).1, Focus::Shot);
                } else if m.t > bat + 0.35 {
                    // Check the rendered view, including its limits on turning.
                    let view = eyes.view(&stance, head_moved(&m), 16.0 / 9.0);
                    let [x, y] = view.project(p.path.at(m.t), [1280, 720]).unwrap();
                    assert!((x - 640.0).hypot(y - 360.0) < 24.0, "{hand:?} {stroke:?}");
                }
                m.t += dt;
            }
            let early = Shot {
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
                    t,
                    first_person: true,
                    sides: Sides::drawn(Default::default(), 0),
                };
                track(&mut eyes, &m, dt);
                if (-1.2..-TO_THE_HAND).contains(&t) {
                    let head = figure::joint(&people::bowler(bowler, t), Joint::Head)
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
}
