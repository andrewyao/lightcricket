//! The ground: the outfield and the pitch, the rope and its boards, the
//! stands and their crowd, sight screens, and the floodlights. It never
//! changes, so it is built once.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec3};
use lightrender::scene::along;
use lightrender::{Environment, Grade, Instance, Material, Shape};

use art::surface;
use game::ground::{MID, PITCH, PITCH_HALF_WIDTH, ROPE};

use crate::kit::wicket;

const GRASS: [f32; 3] = [0.33, 0.55, 0.22];
const CLAY: [f32; 3] = [0.7, 0.62, 0.45];
const CONCRETE: [f32; 3] = [0.62, 0.62, 0.6];
const SEAT_BACK: [f32; 3] = [0.15, 0.17, 0.22];

/// The boards stand this far out, past the rope; the stands start here.
const BOARDS: f32 = ROPE + 3.0;
const STANDS: f32 = ROPE + 12.0;

fn at_mid(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, MID + z)
}

/// Each thing that never moves: everything but the striker's wicket,
/// which the ball can break.
pub fn stadium() -> Vec<Instance> {
    let mut out = Vec::new();
    // The outfield, round, 2 cm proud of the ground plane past it: level
    // with it, the two would fight for every pixel and flicker.
    out.push(
        Instance::new(
            Shape::Cylinder,
            at_mid(0.0, 0.01, 0.0),
            Vec3::new(2.0 * (ROPE + 6.0), 0.02, 2.0 * (ROPE + 6.0)),
            0.0,
            GRASS,
        )
        .with_material(Material::Grass)
        .with_surface(surface::OUTFIELD),
    );
    out.push(
        Instance::new(
            Shape::Box,
            at_mid(0.0, 0.02, 0.0),
            Vec3::new(2.0 * PITCH_HALF_WIDTH, 0.02, PITCH + 5.0),
            0.0,
            CLAY,
        )
        .with_surface(surface::PITCH),
    );
    out.extend(wicket(PITCH, None));
    // The rope, in short straight lengths.
    let rope_bits = 160;
    for i in 0..rope_bits {
        let a = |k: usize| {
            let t = k as f32 / rope_bits as f32 * TAU;
            at_mid(ROPE * t.sin(), 0.05, ROPE * t.cos())
        };
        out.push(along(
            Shape::Cylinder,
            a(i),
            a(i + 1),
            0.09,
            [0.95, 0.85, 0.15],
            Material::Fabric,
        ));
    }
    // Lit boards just past it.
    let boards = 72;
    for i in 0..boards {
        let t = (i as f32 + 0.5) / boards as f32 * TAU;
        let len = TAU * BOARDS / boards as f32;
        out.push(
            Instance::new(
                Shape::Box,
                at_mid(BOARDS * t.sin(), 0.45, BOARDS * t.cos()),
                Vec3::new(len, 0.9, 0.12),
                t,
                [0.2; 3],
            )
            .with_surface(surface::BOARDS),
        );
    }
    stands(&mut out);
    // A sight screen behind each end, in front of the stands.
    for (z, w) in [(PITCH + 58.0, 22.0), (-60.0, 22.0)] {
        out.push(Instance::new(
            Shape::Box,
            Vec3::new(0.0, 4.5, z),
            Vec3::new(w, 9.0, 0.6),
            0.0,
            [0.96, 0.96, 0.95],
        ));
        out.push(
            Instance::new(
                Shape::Box,
                Vec3::new(0.0, 0.25, z),
                Vec3::new(w + 1.0, 0.5, 2.0),
                0.0,
                CONCRETE,
            )
            .with_material(Material::Concrete),
        );
    }
    floodlights(&mut out);
    out
}

/// Tiered stands round the ground: a raked bowl of seats, a wall at the
/// front, and a roof over the back rows. The sight screens' arcs are
/// left lower.
fn stands(out: &mut Vec<Instance>) {
    let sections = 40;
    let depth: f32 = 30.0;
    let rise: f32 = 18.0;
    let rake = (rise / depth).atan();
    for i in 0..sections {
        let t = (i as f32 + 0.5) / sections as f32 * TAU;
        let behind_screen = t.cos().abs() > 0.97;
        let len = TAU * (STANDS + depth / 2.0) / sections as f32 * 1.02;
        let (r0, lift) = if behind_screen {
            (STANDS + 6.0, 4.0)
        } else {
            (STANDS, 2.2)
        };
        let out_dir = Vec3::new(t.sin(), 0.0, t.cos());
        let side = Vec3::new(t.cos(), 0.0, -t.sin());
        let yaw = Quat::from_rotation_y(t);
        let mid =
            at_mid(0.0, 0.0, 0.0) + out_dir * (r0 + depth / 2.0) + Vec3::Y * (lift + rise / 2.0);
        // The seating: a slab tilted up and away from the ground.
        let tilt = yaw * Quat::from_rotation_x(-rake);
        out.push(
            Instance {
                model: Mat4::from_scale_rotation_translation(
                    Vec3::new(len, 1.0, (depth * depth + rise * rise).sqrt()),
                    tilt,
                    mid,
                ),
                ..Instance::new(Shape::Box, Vec3::ZERO, Vec3::ONE, 0.0, SEAT_BACK)
            }
            .with_surface(surface::CROWD),
        );
        // The wall under its front edge, and the concourse under it all.
        let front = at_mid(0.0, 0.0, 0.0) + out_dir * r0;
        out.push(
            Instance {
                model: Mat4::from_scale_rotation_translation(
                    Vec3::new(len, lift + 0.6, 1.0),
                    yaw,
                    front + Vec3::Y * (lift + 0.6) / 2.0,
                ),
                ..Instance::new(Shape::Box, Vec3::ZERO, Vec3::ONE, 0.0, CONCRETE)
            }
            .with_material(Material::Concrete),
        );
        out.push(
            Instance {
                model: Mat4::from_scale_rotation_translation(
                    Vec3::new(len, lift + rise, 2.0),
                    yaw,
                    front + out_dir * (depth + 1.0) + Vec3::Y * (lift + rise) / 2.0,
                ),
                ..Instance::new(Shape::Box, Vec3::ZERO, Vec3::ONE, 0.0, CONCRETE)
            }
            .with_material(Material::Concrete),
        );
        // The roof over the back half, on a post at its front.
        if !behind_screen {
            let roof = at_mid(0.0, 0.0, 0.0)
                + out_dir * (r0 + depth * 0.62)
                + Vec3::Y * (lift + rise + 5.0);
            out.push(
                Instance {
                    model: Mat4::from_scale_rotation_translation(
                        Vec3::new(len, 0.4, depth * 0.85),
                        yaw * Quat::from_rotation_x(0.08),
                        roof,
                    ),
                    ..Instance::new(Shape::Box, Vec3::ZERO, Vec3::ONE, 0.0, [0.85, 0.87, 0.9])
                }
                .with_material(Material::Metal),
            );
            if i % 2 == 0 {
                let foot =
                    at_mid(0.0, 0.0, 0.0) + out_dir * (r0 + depth * 0.25) + side * (len / 2.0);
                out.push(along(
                    Shape::Cylinder,
                    foot + Vec3::Y * lift,
                    foot + Vec3::Y * (lift + rise + 5.0),
                    0.35,
                    [0.8; 3],
                    Material::Metal,
                ));
            }
        }
    }
}

/// Four light towers between the stands' corners.
fn floodlights(out: &mut Vec<Instance>) {
    for k in 0..4 {
        let t = (k as f32 + 0.5) * TAU / 4.0;
        let out_dir = Vec3::new(t.sin(), 0.0, t.cos());
        let foot = at_mid(0.0, 0.0, 0.0) + out_dir * (STANDS + 40.0);
        let top = foot + Vec3::Y * 58.0 - out_dir * 4.0;
        out.push(along(
            Shape::Cylinder,
            foot,
            top,
            1.4,
            [0.75, 0.76, 0.78],
            Material::Metal,
        ));
        let yaw = t + PI;
        out.push(
            Instance::new(
                Shape::Box,
                top + Vec3::Y * 3.0,
                Vec3::new(12.0, 7.0, 1.0),
                yaw,
                [0.3, 0.3, 0.32],
            )
            .with_material(Material::Metal),
        );
        for row in 0..3 {
            for col in 0..5 {
                let side = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
                let p = top + Vec3::Y * (1.0 + 2.0 * row as f32) + side * (-4.8 + 2.4 * col as f32)
                    - out_dir * 0.6;
                out.push(
                    Instance::new(
                        Shape::Box,
                        p,
                        Vec3::new(2.0, 1.6, 0.2),
                        yaw,
                        [1.0, 0.98, 0.9],
                    )
                    .with_material(Material::Glow),
                );
            }
        }
    }
}

/// A clear afternoon, the sun high behind the striker's shoulder.
pub fn environment() -> Environment {
    Environment {
        sky: [0.5, 0.7, 0.93],
        ground: [0.3, 0.46, 0.22],
        // High, and a little to the side: the stands' and roofs' shadows
        // stay by them, off the field.
        sun: Vec3::new(0.32, 0.92, -0.2),
        sun_color: [1.05, 0.98, 0.9],
        haze: [0.92, 0.95, 1.0, 0.35],
        ground_material: Material::Grass,
        fog: [260.0, 700.0],
        grade: Grade {
            contrast: 1.06,
            saturation: 1.05,
            vignette: 0.18,
            ..Grade::NONE
        },
        metres_per_unit: 1.0,
    }
}
