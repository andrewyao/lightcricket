//! The ground from above, for the corner of the screen: the rope, the ring,
//! the pitch, and a dot for everyone on it. The bowler's end is at the top,
//! so what is to the left on it is to the batter's left.

use std::fmt::Write;

use glam::Vec3;

use game::ground::{MID, PITCH, RING, ROPE};

use crate::frame::Scene;

/// How many of a scene's figures field: they come first, then the umpire,
/// then the batters.
const FIELDERS: usize = 11;

/// Where `p` is on the map, in metres from its middle.
fn spot(p: Vec3) -> [f32; 2] {
    [-p.x, MID - p.z]
}

/// The map of `scene` as an SVG, with the ball on it once `hit`.
pub fn svg(scene: &Scene, hit: bool) -> String {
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
        let [x, y] = spot(p);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Input, Session};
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
            s.input(Input::Hand(hand), 0.0);
            s.input(Input::Go, 0.0);
            let now = s.release;
            let field = s.delivery.field;
            let (view, scene) = crate::frame::build(&mut s, &[], now, 0.0, 1.6);
            let map = svg(&scene, false);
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
            let [x, _] = dots(&svg(&away, true), "ball")[0];
            assert!(
                x < -60.0 && x > -ROPE - 2.0,
                "at the rope, to the left: {x}"
            );
        }
    }
}
