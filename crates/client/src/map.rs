//! The ground from above, for the corner of the screen: the rope, the ring,
//! the pitch, and a dot for everyone on it. The bowler's end is at the top,
//! so what is to the left on it is to the batter's left; or for a player who
//! bowls, the other way up.

use std::fmt::Write;

use glam::{Vec2, Vec3};

use game::delivery::{Bowler, Length};
use game::ground::{MID, PITCH, POPPING, RING, ROPE};
use game::stance::Hand;

use crate::frame::Scene;

/// How many of a scene's figures field: they come first, then the umpire,
/// then the batters.
const FIELDERS: usize = 11;

/// Where `p` is on the map, in metres from its middle.
fn spot(p: Vec3) -> [f32; 2] {
    [-p.x, MID - p.z]
}

/// The map of `scene` as an SVG, with the ball on it once `hit`, and the
/// batter's end at the top for one who is `bowling`.
pub fn svg(scene: &Scene, hit: bool, bowling: bool) -> String {
    let edge = ROPE + 3.0;
    let mut out = format!(
        "<svg viewBox=\"-{edge} -{edge} {0} {0}\"><circle class=\"rope\" r=\"{ROPE}\"/>\
         <rect class=\"ring\" x=\"-{RING}\" y=\"{1}\" width=\"{2}\" height=\"{3}\" rx=\"{RING}\"/>\
         <rect class=\"pitch\" x=\"-2\" y=\"-{MID}\" width=\"4\" height=\"{PITCH}\"/>",
        2.0 * edge,
        -MID - RING,
        2.0 * RING,
        PITCH + 2.0 * RING,
    );
    let mut dot = |class: &str, r: f32, p: Vec3| {
        let [x, y] = spot(p).map(|v| if bowling { -v } else { v });
        // Writing to a string cannot fail.
        let _ = write!(
            out,
            "<circle class=\"{class}\" r=\"{r}\" cx=\"{x:.1}\" cy=\"{y:.1}\"/>"
        );
    };
    for f in scene.figures.iter().take(FIELDERS) {
        dot("fielder", 4.0, f.feet);
    }
    for f in scene.figures.iter().skip(FIELDERS + 1) {
        dot("bat", 3.4, f.feet);
    }
    if hit {
        let far = Vec3::new(0.0, 0.0, MID);
        let ball = far + (scene.ball.with_y(0.0) - far).clamp_length_max(ROPE + 1.0);
        dot("ball", 3.6, ball);
    }
    out.push_str("</svg>");
    out
}

/// How far down the pitch from the stumps the plan of it goes, in metres, and
/// how many times too wide it is, for a small step across to show.
const PLAN_TO: f32 = 11.6;
const PLAN_WIDE: f32 = 1.7;

/// The lengths a `kind` of bowler pitches, down to `to` metres from the
/// stumps, the fullest first: each with where it starts and ends.
pub fn lengths(kind: Bowler, to: f32) -> Vec<(Length, f32, f32)> {
    const STEP: f32 = 0.05;
    let mut out: Vec<(Length, f32, f32)> = Vec::new();
    for k in 0..(to / STEP).round() as usize {
        let (from, until) = (k as f32 * STEP, (k + 1) as f32 * STEP);
        let length = Length::of(kind, from);
        match out.last_mut() {
            Some(last) if last.0 == length => last.2 = until,
            _ => out.push((length, from, until)),
        }
    }
    out
}

/// What to call `length` where there is little room.
pub fn short_name(length: Length) -> &'static str {
    let name = length.name();
    name.split(' ').next().unwrap_or(name)
}

/// The batter's end of the pitch from above as an SVG, as the bowler sees it:
/// what a ball that lands on each part is, the `spot` meant, and where the last
/// one `landed`.
pub fn plan(kind: Bowler, hand: Hand, spot: Vec2, landed: Option<Vec2>) -> String {
    let half = 1.5 * PLAN_WIDE;
    let mut out = format!(
        "<svg viewBox=\"-{half} -1.1 {} {}\"><rect class=\"pitch\" x=\"-{half}\" y=\"-1.1\" \
         width=\"{0}\" height=\"{1}\" rx=\"0.25\"/>",
        2.0 * half,
        PLAN_TO + 1.1,
    );
    for (length, top, until) in lengths(kind, PLAN_TO) {
        let tall = until - top;
        let short = short_name(length);
        // Writing to a string cannot fail.
        let _ = write!(
            out,
            "<rect class=\"band {}\" x=\"-{half}\" y=\"{top:.2}\" width=\"{}\" height=\"{tall:.2}\"/>",
            short.to_lowercase(),
            2.0 * half,
        );
        if tall > 0.7 {
            let y = top + tall / 2.0 + 0.24;
            let _ = write!(out, "<text x=\"0\" y=\"{y:.2}\">{short}</text>");
        }
    }
    let off = -hand.side() * (half - 0.75);
    let _ = write!(
        out,
        "<path class=\"crease\" d=\"M-{half} {POPPING} H{half} M-0.35 0 H0.35\"/>\
         <text class=\"side\" x=\"{off:.2}\" y=\"-0.4\">Off</text>\
         <text class=\"side\" x=\"{:.2}\" y=\"-0.4\">Leg</text>",
        -off,
    );
    if let Some(at) = landed.filter(|at| at.y > -1.0 && at.y < PLAN_TO) {
        let _ = write!(
            out,
            "<circle class=\"landed\" r=\"0.26\" cx=\"{:.2}\" cy=\"{:.2}\"/>",
            at.x * PLAN_WIDE,
            at.y,
        );
    }
    let _ = write!(
        out,
        "<circle class=\"spot\" r=\"0.42\" cx=\"{:.2}\" cy=\"{:.2}\"/></svg>",
        spot.x * PLAN_WIDE,
        spot.y,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;
    use game::stance::Hand;

    /// The dots of a `class` on `svg`: where each is.
    fn dots(svg: &str, class: &str) -> Vec<[f32; 2]> {
        svg.split("<circle ")
            .filter(|c| c.starts_with(&format!("class=\"{class}\"")))
            .map(|c| {
                ["cx", "cy"].map(|k| {
                    let from = c.split(&format!("{k}=\"")).nth(1).unwrap();
                    from.split('"').next().unwrap().parse().unwrap()
                })
            })
            .collect()
    }

    #[test]
    fn the_map_has_everyone_the_right_way_round_for_both_hands() {
        art::installed();
        for hand in [Hand::Right, Hand::Left] {
            let mut s = Session::new(5);
            s.openers[0][0].hand = hand;
            s.open(0.0);
            let now = s.release;
            let field = s.delivery.field;
            let (view, scene) = crate::frame::build(&mut s, &[], now, 0.0, 1.6);
            let map = svg(&scene, false, false);
            let fielders = dots(&map, "fielder");
            assert_eq!(fielders.len(), 11);
            assert_eq!(dots(&map, "bat").len(), 2);
            assert!(dots(&map, "ball").is_empty(), "not hit yet");
            for (f, [x, y]) in field.iter().zip(&fielders) {
                // In front of the batter is up the map.
                if f.at.y > 25.0 {
                    assert!(*y < -10.0, "{}: {y}", f.name);
                }
                // One in sight is on the same side of the map as of the
                // screen.
                let clip = view.view_proj() * Vec3::new(f.at.x, 1.0, f.at.y).extend(1.0);
                if clip.w > 1.0 && f.at.x.abs() > 5.0 {
                    assert_eq!(clip.x > 0.0, *x > 0.0, "{hand:?} {}", f.name);
                }
            }
            let [_, y] = dots(&map, "bat")[1];
            assert!(y > 0.0, "the striker is at the foot of it");
            let mut away = scene.clone();
            away.ball = Vec3::new(90.0, 3.0, MID);
            let [x, _] = dots(&svg(&away, true, false), "ball")[0];
            assert!(
                x < -60.0 && x > -ROPE - 2.0,
                "at the rope, to the left: {x}"
            );
        }
    }

    #[test]
    fn the_map_is_turned_round_for_a_bowler() {
        art::installed();
        let mut s = Session::new(5);
        s.open(0.0);
        let now = s.release;
        let (_, scene) = crate::frame::build(&mut s, &[], now, 0.0, 1.6);
        let [batter, bowler] = [false, true].map(|b| dots(&svg(&scene, false, b), "fielder"));
        for ([x, y], [u, v]) in batter.into_iter().zip(bowler) {
            assert!((x + u).abs() < 0.01 && (y + v).abs() < 0.01);
        }
    }

    #[test]
    fn the_plan_shows_the_spot_and_names_each_length_once() {
        for kind in [Bowler::Pace, Bowler::Spin] {
            let plan = plan(kind, Hand::Right, Vec2::new(-0.5, 5.0), None);
            let [x, y] = dots(&plan, "spot")[0];
            assert!(x < 0.0 && y == 5.0, "off is to the left of a bowler");
            assert!(dots(&plan, "landed").is_empty());
            for name in ["Yorker", "Full", "Good", "Short"] {
                assert_eq!(
                    plan.matches(&format!(">{name}<")).count(),
                    1,
                    "{kind:?} {name}"
                );
            }
        }
    }
}
