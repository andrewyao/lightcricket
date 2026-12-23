//! One frame: what the session shows at a moment, and from where.

use glam::{Mat4, Vec3};
use lightrender::figure::{self, Figure, Joint};
use lightrender::{Grade, Instance, Placed, SceneDraw, Veil, View};

use game::delivery::Delivery;
use game::play::Played;
use game::shot::{self, Shot, Stroke};
use game::stance::Stance;

use crate::camera::{self, Angle, Eyes, Focus};
use crate::kit::{BatPose, ball, bat, wicket};
use crate::nation::Sides;
use crate::people;
use crate::session::{Person, Phase, Session};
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
    let held = if m.t < 0.0 {
        Some(people::ball_in_hand(m.delivery.bowler, m.t))
    } else {
        m.played.and_then(|p| people::held(p, m.t))
    };
    let mut leather = ball(held.unwrap_or_else(|| path.at(m.t)));
    let mut veils = Vec::new();
    if held.is_none() {
        // Cosmetic seam rotation, independent of the simulated flight.
        leather.model *= Mat4::from_rotation_x(m.t * 48.0);
        veils = trail(|t| path.at(t), m.t, path.vel(m.t));
    }
    instances.push(leather);
    let (pose, body) = swung(m, m.first_person);
    instances.extend(bat(&pose));

    let field = m.delivery.field;
    let mut figures = people::others(&field, m.delivery.bowler, m.played, m.sides, m.t);
    let mut models = Vec::new();
    instances.extend(people::carried(&figures, Some(0), &mut models));
    let striker = if m.first_person {
        people::batter_within(&m.stance, &pose, &body)
    } else {
        people::batter(&m.stance, &pose, &body)
    };
    let striker = people::dressed(striker, m.sides.batting.strip());
    let gloves = people::grip(&striker, &pose, m.stance.hand);
    people::cuffs(&mut instances, &striker, &gloves);
    models.extend(gloves);
    figures.push(striker);
    Scene {
        instances,
        veils,
        figures,
        models,
        env: None,
        seconds,
    }
}

/// Brief motion blur in the colour of the leather. Two crossed ribbons
/// keep it visible from either side, following bounces and deflections.
fn trail(at: impl Fn(f32) -> Vec3, t: f32, velocity: Vec3) -> Vec<Veil> {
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
        let end = at(t - v * t.min(0.026));
        let color = [0.78, 0.105, 0.052, 0.32 * strength * (1. - u)];
        for axis in [right, dir.cross(right)] {
            let a = axis * game::ball::RADIUS * (1. - 0.55 * u);
            let b = axis * game::ball::RADIUS * (1. - 0.55 * v);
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
/// goes with it.
pub fn head_moved(m: &Moment) -> Vec3 {
    let (pose, body) = swung(m, true);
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
        Phase::Menu | Phase::Break | Phase::Over => {
            let delivery = &session.delivery;
            let m = Moment {
                delivery,
                played: None,
                stance: Stance::new(session.hands[0]),
                shot: None,
                backlift: Backlift::Timed,
                told: None,
                t: -3.5 + (seconds % 1.0) * 0.0,
                first_person: false,
                sides: session.sides,
            };
            (camera::orbit(seconds, aspect), scene(ground, &m, seconds))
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
            };
            if session.person == Person::Third {
                let (at, focus) = watching(&m);
                session.eyes.follow_from_behind(at, focus, dt);
                return (
                    session.eyes.view_from_behind(aspect),
                    scene(ground, &m, seconds),
                );
            }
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
                // As far up as the player had it, lifted in good time.
                backlift: match session.backlift {
                    Backlift::Timed => Backlift::Timed,
                    Backlift::Held(lift) => Backlift::Held(lift * Backlift::Timed.at(t)),
                },
                told: session.told,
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

    #[test]
    fn motion_blur_stays_on_the_flight_and_fades_towards_release() {
        let velocity = Vec3::NEG_Z * 30.;
        let at = |t: f32| velocity * t;
        assert!(trail(at, 0., velocity).is_empty());
        assert!(trail(at, 1., Vec3::ZERO).is_empty());

        let t = 0.01;
        let blur = trail(at, t, velocity);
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
