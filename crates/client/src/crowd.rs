//! The people in the stands. The row by the parapet is solid; those behind
//! are painted on the stands by `custom_crowd` in surfaces.wgsl, which
//! is told here what to do and what to wear. Both get up for their side.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};
use lightrender::scene::along;
use lightrender::{Instance, Material, Shape};

use art::surface;
use game::ground::{MID, STANDS, TIER_DEPTH, TIER_RISE, seats};
use game::play::Outcome;

use crate::frame::Moment;
use crate::people;
use crate::stadium::SECTIONS;

/// How the crowd takes what it sees.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Mood {
    /// 0 sitting, to 1 with everyone who is glad of it up.
    pub up: f32,
    /// Whether it is the batting side that did well, not the fielders.
    pub batting: bool,
    /// Where in a wave of the arms they are: 0 to 1, over and over.
    pub beat: f32,
    /// The shirts of the batting side's followers, then the fielders'.
    pub shirts: [[f32; 3]; 2],
}

/// Seconds the crowd takes to get to its feet, and waves of the arms a second.
const RISES: f32 = 0.7;
const WAVES: f32 = 1.4;

/// What the crowd makes of `m`: by the ball's clock, so that a replay shows
/// what was seen.
pub fn mood(m: &Moment) -> Mood {
    let glad = m.played.and_then(|p| {
        let batting = matches!(p.outcome, Outcome::Four | Outcome::Six);
        let from = if batting {
            p.live
        } else {
            people::celebrates(p)
        };
        Some((from?, batting))
    });
    let (up, batting) = glad.map_or((0.0, true), |(from, batting)| {
        (((m.t - from) / RISES).clamp(0.0, 1.0), batting)
    });
    Mood {
        up,
        batting,
        beat: if m.still {
            0.25
        } else {
            (m.t * WAVES).rem_euclid(1.0)
        },
        shirts: [m.sides.batting, m.sides.fielding].map(|n| n.strip().shirt),
    }
}

/// Bits in each channel of a colour that reach a surface whole, as
/// `custom_letter` has it too.
const LEVELS: f32 = 32768.0;

/// `mood` as the colour of a stand, for `custom_crowd` to unpack; `solid` if
/// its front rows are not painted.
pub fn colour(mood: &Mood, solid: bool) -> [f32; 3] {
    let level = |x: f32, most: f32| (x.clamp(0.0, 1.0) * most).round() as u32;
    let shirt = |c: [f32; 3]| level(c[0], 31.0) << 10 | level(c[1], 31.0) << 5 | level(c[2], 31.0);
    let beat = (mood.beat * 512.0) as u32 % 512;
    let how =
        u32::from(solid) << 14 | u32::from(mood.batting) << 13 | level(mood.up, 15.0) << 9 | beat;
    [how, shirt(mood.shirts[0]), shirt(mood.shirts[1])]
        .map(|bits| art::letters::to_srgb(bits as f32 / LEVELS))
}

/// Rows of solid people, each this far behind the last, and how far apart
/// they sit. `custom_crowd` leaves that many rows' seats empty. A second
/// would make a frame take a sixth longer than the paint alone.
const ROWS: usize = 1;
const ROW: f32 = 0.84;
const APART: f32 = 0.6;
/// Half the width of the stairs up the middle of each section.
const STAIRS: f32 = 0.6;

const SKINS: [[f32; 3]; 5] = [
    [0.78, 0.56, 0.43],
    [0.62, 0.41, 0.28],
    [0.42, 0.26, 0.17],
    [0.26, 0.15, 0.1],
    [0.86, 0.66, 0.54],
];
const HAIR: [[f32; 3]; 5] = [
    [0.03, 0.02, 0.018],
    [0.09, 0.05, 0.03],
    [0.02, 0.018, 0.02],
    [0.42, 0.29, 0.13],
    [0.55, 0.54, 0.52],
];
/// What those who follow neither side have on.
const PLAIN: [[f32; 3]; 6] = [
    [0.72, 0.74, 0.76],
    [0.1, 0.2, 0.42],
    [0.6, 0.16, 0.13],
    [0.16, 0.36, 0.3],
    [0.68, 0.56, 0.38],
    [0.14, 0.15, 0.18],
];

/// An even spread of numbers in 0..1, always the same for one `of` one seat.
fn pick(seat: u32, of: u32) -> f32 {
    let mut h = seat.wrapping_mul(0x9E37_79B1) ^ of.wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1 << 24) as f32
}

fn one<T: Copy>(from: &[T], u: f32) -> T {
    from[((u * from.len() as f32) as usize).min(from.len() - 1)]
}

/// The solid people by the parapet, in `mood`.
pub fn front_rows(mood: &Mood, out: &mut Vec<Instance>) {
    let slope = TIER_RISE.atan2(TIER_DEPTH);
    for section in 0..SECTIONS {
        let turn = section as f32 * TAU / SECTIONS as f32;
        for row in 0..ROWS {
            let from = STANDS + 0.45 + row as f32 * ROW * slope.cos();
            let half = from * (PI / SECTIONS as f32).tan() - 0.3;
            let across = (2.0 * half / APART) as usize;
            for k in 0..across {
                let seat = ((section * ROWS + row) * 100 + k) as u32;
                let x = (k as f32 + 0.5) * 2.0 * half / across as f32 - half;
                if x.abs() < STAIRS || pick(seat, 0) < 0.12 {
                    continue;
                }
                let x = x + (pick(seat, 1) - 0.5) * 0.12;
                let Some(floor) = seats(from, 0.0) else {
                    continue;
                };
                let at = Quat::from_rotation_y(turn) * Vec3::new(x, 0.0, from)
                    + Vec3::new(0.0, floor, MID);
                spectator(seat, at, turn + PI, mood, out);
            }
        }
    }
}

/// Whoever has `seat`, there at `at`, facing the way `yaw` does.
fn spectator(seat: u32, at: Vec3, yaw: f32, mood: &Mood, out: &mut Vec<Instance>) {
    let follows = pick(seat, 2);
    let (shirt, joins) = if follows < 0.34 {
        (mood.shirts[0], if mood.batting { 1.0 } else { 0.0 })
    } else if follows < 0.6 {
        (mood.shirts[1], if mood.batting { 0.0 } else { 1.0 })
    } else {
        (one(&PLAIN, pick(seat, 3)), 0.6)
    };
    let shade = 0.75 + 0.25 * pick(seat, 4);
    let shirt = shirt.map(|c| c * shade);
    let skin = one(&SKINS, pick(seat, 5));
    // Not all at once.
    let up = if pick(seat, 6) < joins {
        let late = 0.5 * pick(seat, 7);
        let u = ((mood.up - late) / 0.5).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    } else {
        0.0
    };
    let wave = (TAU * (mood.beat + pick(seat, 8))).sin();
    let size = 0.92 + 0.16 * pick(seat, 9);
    let turned = yaw + (pick(seat, 10) - 0.5) * 0.7 * (1.0 - up);
    let turn = Quat::from_rotation_y(turned);
    let seated = at + Vec3::Y * (0.42 * up + 0.05 * up * wave.abs());
    let p = |x: f32, y: f32, z: f32| seated + turn * Vec3::new(x, y, z) * size;
    let mut piece = |shape, at, size: Vec3, color, material| {
        out.push(Instance::new(shape, at, size, turned, color).with_material(material));
    };
    piece(
        Shape::Rounded,
        p(0.0, 0.3, 0.0),
        Vec3::new(0.42, 0.58, 0.25) * size,
        shirt,
        Material::Fabric,
    );
    let face = Vec3::new(0.185, 0.24, 0.21) * size;
    piece(
        Shape::Sphere,
        p(0.0, 0.74, 0.02),
        face,
        skin,
        Material::Plain,
    );
    let hat = pick(seat, 11);
    if hat < 0.3 {
        let of = if hat < 0.18 { shirt } else { [0.86, 0.85, 0.8] };
        let crown = Vec3::new(0.21, 0.1, 0.23) * size;
        let brim = Vec3::new(0.3, 0.015, 0.34) * size;
        piece(
            Shape::Cylinder,
            p(0.0, 0.83, 0.01),
            crown,
            of,
            Material::Fabric,
        );
        piece(
            Shape::Cylinder,
            p(0.0, 0.79, 0.04),
            brim,
            of,
            Material::Fabric,
        );
    } else {
        // Over the back of the head, and longer on some.
        let long = if hat > 0.72 { 0.14 } else { 0.0 };
        let hair = Vec3::new(0.21, 0.22 + long, 0.21) * size;
        let of = one(&HAIR, pick(seat, 12));
        piece(
            Shape::Sphere,
            p(0.0, 0.79 - long / 2.0, -0.025),
            hair,
            of,
            Material::Plain,
        );
    }
    if up == 0.0 {
        // Sitting, the arms are one piece across the lap: there are hundreds.
        let arms = Vec3::new(0.46, 0.09, 0.12) * size;
        piece(Shape::Box, p(0.0, 0.24, 0.17), arms, skin, Material::Plain);
        return;
    }
    for side in [-1.0, 1.0] {
        let shoulder = p(0.2 * side, 0.5, 0.0);
        let lap = [p(0.25 * side, 0.27, 0.06), p(0.1 * side, 0.2, 0.26)];
        let air = [
            p(0.28 * side, 0.74, 0.03),
            p((0.23 + 0.07 * wave) * side, 1.02, 0.06),
        ];
        let [elbow, hand] = [0, 1].map(|i| lap[i].lerp(air[i], up));
        let limb = |a, b, thick, of, material| along(Shape::Box, a, b, thick, of, material);
        out.push(limb(shoulder, elbow, 0.1, shirt, Material::Fabric));
        out.push(limb(elbow, hand, 0.075, skin, Material::Plain));
    }
}

/// Tells the painted stands among `ground` of `mood`.
pub fn tell(mood: &Mood, ground: &mut [Instance]) {
    for stand in ground
        .iter_mut()
        .filter(|i| i.surface == Some(surface::CROWD))
    {
        let deep = stand.model.z_axis.truncate().length();
        let lower = (deep - TIER_DEPTH.hypot(TIER_RISE)).abs() < 0.01;
        stand.color = colour(mood, lower);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAT: Mood = Mood {
        up: 0.0,
        batting: true,
        beat: 0.25,
        shirts: [[1.0, 0.8, 0.0], [0.0, 0.2, 0.9]],
    };

    fn rows(mood: Mood) -> Vec<Instance> {
        let mut out = Vec::new();
        front_rows(&mood, &mut out);
        out
    }

    #[test]
    fn what_a_stand_is_told_comes_through_whole() {
        let mood = Mood {
            up: 1.0,
            batting: false,
            beat: 0.5,
            ..SAT
        };
        // As the renderer makes a colour linear for a surface.
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let told = colour(&mood, true).map(|c| (linear(c) * LEVELS).round() as u32);
        assert_eq!(told[0], 1 << 14 | 15 << 9 | 256);
        assert_eq!(told[1], 31 << 10 | 25 << 5);
        assert_eq!(told[2], 6 << 5 | 28);
        assert!(colour(&mood, true).iter().all(|c| (0.0..1.0).contains(c)));
    }

    #[test]
    fn the_front_row_is_full_and_gets_up_when_their_side_does_well() {
        let highest = |mood| {
            let y = |i: &Instance| i.model.w_axis.y;
            rows(mood).iter().map(y).fold(0.0, f32::max)
        };
        let (sat, up) = (highest(SAT), highest(Mood { up: 1.0, ..SAT }));
        assert!(up > sat + 0.4, "{sat} {up}");
        let people = rows(SAT)
            .iter()
            .filter(|i| i.shape == Shape::Rounded)
            .count();
        assert!((400..900).contains(&people), "{people}");
    }

    #[test]
    fn everyone_is_behind_the_parapet_and_above_their_seat() {
        for i in rows(SAT) {
            let p = i.model.w_axis.truncate();
            let out = (p - Vec3::Z * MID).with_y(0.0).length();
            assert!(out > STANDS - 0.1 && out < STANDS + 3.0, "{p}");
            assert!(p.y > seats(out.max(STANDS), 0.0).unwrap() - 0.1, "{p}");
        }
    }
}
