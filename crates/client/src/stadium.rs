//! The ground: the outfield and the pitch, the rope and its boards, the
//! stands, sight screens, and the floodlights. It never changes, so it is
//! built once, but for the crowd's mood (see `crowd`).

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec3};
use lightrender::scene::along;
use lightrender::{Environment, Grade, Instance, Material, Shape};

use art::surface;
use game::ground::{
    BOARD_HEIGHT, BOARDS, MID, PITCH, PITCH_HALF_WIDTH, ROPE, STANDS, TIER_DEPTH, TIER_LIFT,
    TIER_RISE, UPPER, UPPER_DEPTH, UPPER_LIFT, UPPER_RISE,
};

use crate::board;

const GRASS: [f32; 3] = [0.295, 0.455, 0.185];
const CLAY: [f32; 3] = [0.695, 0.571, 0.413];
const CONCRETE: [f32; 3] = [0.62, 0.62, 0.6];
const SEAT_BACK: [f32; 3] = [0.15, 0.17, 0.22];

fn at_mid(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, MID + z)
}

/// Each thing that never moves: everything but the striker's wicket,
/// which the ball can break.
pub fn stadium() -> Vec<Instance> {
    let mut out = Vec::new();
    // The outfield, round, 5 mm proud of the ground plane past it: level
    // with it, the two would fight for every pixel and flicker.
    out.push(
        Instance::new(
            Shape::Cylinder,
            at_mid(0.0, -0.005, 0.0),
            Vec3::new(2.0 * (ROPE + 6.0), 0.02, 2.0 * (ROPE + 6.0)),
            0.0,
            GRASS,
        )
        .with_surface(surface::OUTFIELD),
    );
    out.push(
        Instance::new(
            Shape::Box,
            at_mid(0.0, 0.0, 0.0),
            Vec3::new(2.0 * PITCH_HALF_WIDTH, 0.02, PITCH + 5.0),
            0.0,
            CLAY,
        )
        .with_surface(surface::PITCH),
    );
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
            [0.93, 0.89, 0.74],
            Material::Fabric,
        ));
    }
    // Lit boards just past it.
    let boards = 72;
    for i in 0..boards {
        let t = (i as f32 + 0.5) / boards as f32 * TAU;
        let len = 2. * BOARDS * (PI / boards as f32).tan();
        out.push(
            Instance::new(
                Shape::Box,
                at_mid(BOARDS * t.sin(), BOARD_HEIGHT / 2.0, BOARDS * t.cos()),
                Vec3::new(len, BOARD_HEIGHT, 0.12),
                t,
                if i / 3 % 2 == 0 {
                    [0.04, 0.19, 0.34]
                } else {
                    [0.055, 0.39, 0.38]
                },
            )
            .with_surface(surface::BOARDS),
        );
    }
    stands(&mut out);
    // A sight screen behind each end, in front of the stands.
    for z in [MID + board::AWAY, MID - board::AWAY] {
        out.push(
            Instance::new(
                Shape::Box,
                Vec3::new(0.0, board::SIZE.y / 2.0, z),
                board::SIZE,
                0.0,
                [0.96, 0.96, 0.95],
            )
            .with_surface(surface::SCREEN),
        );
        out.push(
            Instance::new(
                Shape::Box,
                Vec3::new(0.0, 0.25, z),
                Vec3::new(board::SIZE.x + 1.0, 0.5, 2.0),
                0.0,
                CONCRETE,
            )
            .with_material(Material::Concrete),
        );
    }
    floodlights(&mut out);
    out
}

const STEEL: [f32; 3] = [0.29, 0.34, 0.39];
const TRIM: [f32; 3] = [0.88, 0.88, 0.84];
const FASCIA: [f32; 3] = [0.065, 0.22, 0.29];
/// How many sections the stands are in, all the way round.
pub const SECTIONS: usize = 40;

/// One radial section of the bowl, looking out from the pitch.
struct Bay {
    yaw: f32,
    radial: Vec3,
    side: Vec3,
}

impl Bay {
    fn at(&self, radius: f32, y: f32) -> Vec3 {
        at_mid(0., y, 0.) + self.radial * radius
    }

    /// Span to the neighbouring radial planes at the given distance.
    fn span(radius: f32) -> f32 {
        2. * radius * (PI / SECTIONS as f32).tan()
    }

    fn slab(&self, radius: f32, y: f32, height: f32, depth: f32, color: [f32; 3]) -> Instance {
        Instance::new(
            Shape::Box,
            self.at(radius, y),
            Vec3::new(Self::span(radius + depth * 0.5), height, depth),
            self.yaw,
            color,
        )
    }

    fn tier(&self, radius: f32, lift: f32, depth: f32, rise: f32) -> Instance {
        // Cover the full width at the rear. Adjacent rakes meet along
        // their radial bisector, hiding the overlap at the front.
        let tilt = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-rise.atan2(depth));
        Instance {
            model: Mat4::from_scale_rotation_translation(
                Vec3::new(Self::span(radius + depth), 0.8, depth.hypot(rise)),
                tilt,
                self.at(radius + depth / 2., lift + rise / 2.),
            ),
            ..Instance::new(Shape::Box, Vec3::ZERO, Vec3::ONE, 0., SEAT_BACK)
        }
        .with_surface(surface::CROWD)
    }

    fn canopy(&self, out: &mut Vec<Instance>) {
        // Cantilevered roof. Each radial rib rests on the rear wall and
        // is braced to a mast by a pair of tension stays.
        out.push(self.slab(95., 28., 0.35, 26., TRIM));
        out.push(self.slab(82., 27.69, 0.85, 0.52, TRIM));
        out.push(self.slab(82., 27.23, 0.16, 0.55, FASCIA));
        out.push(self.slab(106., 13.95, 27.9, 1., CONCRETE));
        let mut beam =
            |a, b, width| out.push(along(Shape::Cylinder, a, b, width, STEEL, Material::Metal));
        let mast = self.at(103., 33.);
        beam(self.at(105., 23.), mast, 0.39);
        beam(mast, self.at(83., 28.), 0.136);
        beam(mast, self.at(108., 28.), 0.18);
        beam(self.at(105., 24.7), self.at(82., 27.5), 0.4);
        for side in [-1., 1.] {
            beam(
                self.at(105., 24.7),
                self.at(83., 27.76) + self.side * side * 6.5,
                0.19,
            );
        }
    }

    /// Stepped, glazed press boxes over the sight screens at the two ends.
    fn pavilion(&self, out: &mut Vec<Instance>) {
        let block = |r, y, w, h, d, color| {
            Instance::new(
                Shape::Box,
                self.at(r, y),
                Vec3::new(w, h, d),
                self.yaw,
                color,
            )
        };
        for (level, width) in [(0., 46.), (1., 43.), (2., 34.)] {
            let y = 12.2 + level * 4.4;
            let r = 91. + level * 1.5;
            out.push(block(r + 6., y + 2.2, width, 4.4, 12., STEEL).with_surface(surface::GLASS));
            out.push(block(r + 4., y + 4.1, width + 2., 0.6, 17., TRIM));
            out.push(block(r - 4.4, y + 3.73, width + 2., 0.18, 0.22, FASCIA));
        }
        for i in -2..=2 {
            let pole = self.at(93., 25.4) + self.side * (i as f32 * 6.);
            out.push(along(
                Shape::Cylinder,
                pole,
                pole + Vec3::Y * 5.,
                0.15,
                STEEL,
                Material::Metal,
            ));
            let flag = if i % 2 == 0 {
                FASCIA
            } else {
                [0.83, 0.25, 0.125]
            };
            out.push(
                Instance::new(
                    Shape::Box,
                    pole + Vec3::new(1.15, 4.1, 0.25),
                    Vec3::new(2.35, 1.33, 0.04),
                    -0.214,
                    flag,
                )
                .with_material(Material::Fabric),
            );
        }
    }
}

fn stands(out: &mut Vec<Instance>) {
    for i in 0..SECTIONS {
        let t = i as f32 * TAU / SECTIONS as f32;
        let bay = Bay {
            yaw: t,
            radial: Vec3::new(t.sin(), 0., t.cos()),
            side: Vec3::new(t.cos(), 0., -t.sin()),
        };
        // Lower bowl and parapet, with a glazed hospitality level above.
        out.push(bay.tier(STANDS, TIER_LIFT, TIER_DEPTH, TIER_RISE));
        out.push(bay.slab(STANDS - 0.2, 1., 2., 0.8, FASCIA));
        out.push(bay.slab(STANDS - 0.2, 2., 0.14, 0.94, TRIM));
        out.push(
            bay.slab(91.5, 10.3, 4., 1.2, STEEL)
                .with_surface(surface::GLASS),
        );
        out.push(bay.slab(90.4, 8.92, 0.28, 1.6, TRIM));
        out.push(bay.slab(89.7, 12., 0.72, 4.4, CONCRETE));
        out.push(bay.slab(87.5, 12.39, 1.14, 0.42, FASCIA));
        out.push(bay.slab(87.5, 13., 0.11, 0.5, TRIM));
        let sector = i % (SECTIONS / 2);
        if sector == 0 {
            bay.pavilion(out);
        } else if sector > 1 && sector < SECTIONS / 2 - 1 {
            out.push(bay.tier(UPPER, UPPER_LIFT, UPPER_DEPTH, UPPER_RISE));
            bay.canopy(out);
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

/// Afternoon sidelight and a little atmospheric perspective across the oval.
pub fn environment() -> Environment {
    Environment {
        sky: [0.48, 0.67, 0.86],
        ground: [0.53, 0.55, 0.41],
        sun: Vec3::new(-0.78, 0.75, -0.31),
        sun_color: [1.12, 1.0, 0.83],
        haze: [0.99, 0.93, 0.89, 0.48],
        ground_material: Material::Grass,
        fog: [32.0, 565.0],
        grade: Grade {
            contrast: 1.015,
            shadows: [1.12, 1.07, 1.025],
            rim: [1.0, 0.88, 0.68, 0.17],
            saturation: 0.90,
            vignette: 0.18,
            ..Grade::NONE
        },
        metres_per_unit: 1.0,
    }
}
