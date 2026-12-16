//! The game's things, built from lightrender's shapes: bat, gloves, ball,
//! and stumps.

use glam::{Mat4, Quat, Vec3};
use lightrender::{Instance, Material, Shape};

use art::surface;
use game::ball::RADIUS;
use game::ground::{STUMP_HEIGHT, WICKET_HALF};

/// `shape` sized `size` along the frame `x`, `y`, `z` (orthonormal and
/// right-handed), centred on `centre`.
pub fn oriented(
    shape: Shape,
    centre: Vec3,
    [x, y, z]: [Vec3; 3],
    size: Vec3,
    color: [f32; 3],
    material: Material,
) -> Instance {
    Instance {
        shape,
        model: Mat4::from_cols(
            (x * size.x).extend(0.0),
            (y * size.y).extend(0.0),
            (z * size.z).extend(0.0),
            centre.extend(1.0),
        ),
        color,
        material,
        surface: None,
    }
}

/// How a bat is held, in the world.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BatPose {
    /// Between the hands on the handle.
    pub grip: Vec3,
    /// From the handle toward the toe.
    pub along: Vec3,
    /// The way the hitting face looks.
    pub face: Vec3,
}

impl BatPose {
    /// The frame (across, along, face): right-handed and orthonormal.
    fn frame(&self) -> [Vec3; 3] {
        let along = self.along.normalize_or(Vec3::NEG_Y);
        let face = self
            .face
            .reject_from_normalized(along)
            .normalize_or(along.any_orthonormal_vector());
        [along.cross(face), along, face]
    }

    /// Where the top and bottom hands hold it.
    pub fn hands(&self) -> (Vec3, Vec3) {
        let along = self.along.normalize_or(Vec3::NEG_Y);
        (self.grip - along * 0.06, self.grip + along * 0.06)
    }
}

const WILLOW: [f32; 3] = [0.86, 0.73, 0.52];
const GRIP: [f32; 3] = [0.1, 0.1, 0.12];
const GLOVE: [f32; 3] = [0.94, 0.94, 0.92];
const NAVY: [f32; 3] = [0.035, 0.085, 0.22];
const BLUE: [f32; 3] = [0.06, 0.31, 0.78];

/// A leg guard in the shin's frame, from the instep to the knee roll.
/// The padded canes curve round the leg and flare at the top.
pub fn pad(out: &mut Vec<Instance>, ankle: Vec3, knee: Vec3, forward: Vec3) {
    let up = (knee - ankle).normalize_or(Vec3::Y);
    let across = up.cross(forward).normalize_or(up.any_orthonormal_vector());
    let front = across.cross(up);
    let length = knee.distance(ankle);
    let mut piece = |x, y, z, w, h, d, color| {
        out.push(
            oriented(
                Shape::Rounded,
                ankle + across * x + up * y + front * z,
                [across, up, front],
                Vec3::new(w, h, d),
                color,
                Material::Fabric,
            )
            .with_surface(surface::PADDING),
        );
    };
    // Straps, binding and quilted shin.
    for y in [0.25, 0.77] {
        piece(0., length * y, 0., 0.146, 0.04, 0.147, NAVY);
    }
    piece(
        0.,
        length * 0.5,
        0.057,
        0.178,
        length,
        0.052,
        [0.59, 0.65, 0.71],
    );
    for i in -3..=3 {
        let x = i as f32;
        piece(
            x * 0.024,
            length * 0.46,
            0.094 - x * x * 0.003,
            0.024,
            length * 0.89,
            0.043,
            GLOVE,
        );
    }
    piece(0., 0.025, 0.087, 0.18, 0.053, 0.085, GLOVE);
    piece(0., 0.052, 0.105, 0.166, 0.012, 0.028, BLUE);
    piece(0., length, 0.07, 0.192, 0.18, 0.075, NAVY);
    for i in -1..=1 {
        piece(
            0.,
            length + i as f32 * 0.05,
            0.097,
            0.184,
            0.049,
            0.07,
            GLOVE,
        );
    }
    piece(0., length, 0.132, 0.058, 0.033, 0.006, BLUE);
    piece(0., length + 0.087, 0.069, 0.18, 0.028, 0.074, GLOVE);
}

/// Helmet with a short peak, ear guards and an open steel grille.
pub fn helmet(out: &mut Vec<Instance>, head: Vec3, yaw: f32, colour: [f32; 3]) {
    let turn = Quat::from_rotation_y(yaw);
    let at = |x, y, z| head + turn * Vec3::new(x, y, z);
    let mut shell = |shape, p, size| out.push(Instance::new(shape, p, size, yaw, colour));
    shell(
        Shape::Sphere,
        at(0., 0.14, 0.012),
        Vec3::new(0.28, 0.24, 0.30),
    );
    shell(
        Shape::Rounded,
        at(0., 0.12, 0.148),
        Vec3::new(0.235, 0.019, 0.15),
    );
    for side in [-1., 1.] {
        shell(
            Shape::Rounded,
            at(side * 0.12, 0.043, -0.018),
            Vec3::new(0.039, 0.15, 0.12),
        );
    }
    // Ear vents and the two fasteners that anchor each side of the grille.
    for side in [-1., 1.] {
        for (y, z, diameter, tint) in [
            (0.044, -0.025, 0.047, GRIP),
            (0.012, 0.019, 0.014, [0.68; 3]),
            (0.093, 0.019, 0.014, [0.68; 3]),
        ] {
            out.push(Instance::new(
                Shape::Sphere,
                at(side * 0.14, y, z),
                Vec3::new(0.006, diameter, diameter),
                yaw,
                tint,
            ));
        }
    }
    let mut bar = |a, b| {
        out.push(lightrender::scene::along(
            Shape::Cylinder,
            a,
            b,
            0.008,
            [0.32, 0.36, 0.4],
            Material::Metal,
        ))
    };
    for y in [-0.034, 0.005] {
        bar(at(-0.085, y, 0.172), at(0.085, y, 0.172));
        for side in [-1., 1.] {
            bar(
                at(side * 0.085, y, 0.172),
                at(side * 0.136, y + 0.04, 0.015),
            );
        }
    }
    for side in [-1., 1.] {
        bar(
            at(side * 0.085, -0.034, 0.172),
            at(side * 0.115, 0.12, 0.073),
        );
    }
}

/// A bat, and the gloves on it if `gloves`.
pub fn bat(pose: &BatPose, gloves: bool) -> Vec<Instance> {
    let f = pose.frame();
    let [_, along, face] = f;
    let at = |u: f32, back: f32| pose.grip + along * u - face * back;
    let mut out = vec![
        oriented(
            Shape::Cylinder,
            at(-0.02, 0.0),
            f,
            Vec3::new(0.036, 0.3, 0.036),
            GRIP,
            Material::Fabric,
        ),
        oriented(
            Shape::Rounded,
            at(0.41, 0.0),
            f,
            Vec3::new(0.108, 0.56, 0.04),
            WILLOW,
            Material::Plain,
        )
        .with_surface(surface::WILLOW),
        // The spine down the back.
        oriented(
            Shape::Rounded,
            at(0.44, 0.025),
            f,
            Vec3::new(0.055, 0.42, 0.03),
            WILLOW,
            Material::Plain,
        )
        .with_surface(surface::WILLOW),
        // A maker's sticker on the face.
        oriented(
            Shape::Box,
            at(0.33, -0.021),
            f,
            Vec3::new(0.09, 0.16, 0.002),
            NAVY,
            Material::Plain,
        )
        .with_surface(surface::DECAL),
        oriented(
            Shape::Rounded,
            at(0.687, 0.),
            f,
            Vec3::new(0.108, 0.014, 0.041),
            NAVY,
            Material::Plain,
        ),
    ];
    if gloves {
        let (top, bottom) = pose.hands();
        for (p, side) in [(top, -1.), (bottom, 1.)] {
            out.push(
                oriented(
                    Shape::Rounded,
                    p,
                    f,
                    Vec3::new(0.11, 0.108, 0.113),
                    GLOVE,
                    Material::Fabric,
                )
                .with_surface(surface::GLOVE),
            );
            for finger in 0..4 {
                let offset = (finger as f32 - 1.5) * 0.027;
                out.push(
                    oriented(
                        Shape::Rounded,
                        p + along * offset - face * 0.039,
                        f,
                        Vec3::new(0.122, 0.026, 0.061),
                        GLOVE,
                        Material::Fabric,
                    )
                    .with_surface(surface::PADDING),
                );
            }
            out.push(
                oriented(
                    Shape::Rounded,
                    p + f[0] * side * 0.052 - face * 0.035,
                    f,
                    Vec3::new(0.054, 0.088, 0.071),
                    GLOVE,
                    Material::Fabric,
                )
                .with_surface(surface::PADDING),
            );
        }
    }
    out
}

/// The ball at `p`, a touch larger than life so it reads at 20 metres.
pub fn ball(p: Vec3) -> Instance {
    Instance::new(
        Shape::Sphere,
        p,
        Vec3::splat(RADIUS * 2.0 * 1.2),
        0.0,
        [0.66, 0.025, 0.018],
    )
    .with_surface(surface::BALL)
}

const STUMP: [f32; 3] = [0.93, 0.89, 0.78];
const STUMP_RADIUS: f32 = 0.018;

/// The wicket at `z`. `broken` is how long since the ball hit it, and at
/// what x: the stumps it struck lean back, and the bails fly.
pub fn wicket(z: f32, broken: Option<(f32, f32)>) -> Vec<Instance> {
    let gap = WICKET_HALF - STUMP_RADIUS;
    let mut out = Vec::with_capacity(5);
    for (i, x) in [-gap, 0.0, gap].into_iter().enumerate() {
        let lean = match broken {
            Some((since, hit)) if (x - hit).abs() < 0.09 => {
                (since * 7.0).min(0.9 + 0.2 * i as f32) * if i == 1 { 1.0 } else { 0.7 }
            }
            _ => 0.0,
        };
        let model = Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_quat(Quat::from_rotation_x(-lean))
            * Mat4::from_scale_rotation_translation(
                Vec3::new(STUMP_RADIUS * 2.0, STUMP_HEIGHT, STUMP_RADIUS * 2.0),
                Quat::IDENTITY,
                Vec3::Y * STUMP_HEIGHT / 2.0,
            );
        out.push(
            Instance {
                model,
                ..Instance::new(Shape::Cylinder, Vec3::ZERO, Vec3::ONE, 0.0, STUMP)
            }
            .with_material(Material::Wood),
        );
    }
    for (i, x) in [-gap / 2.0, gap / 2.0].into_iter().enumerate() {
        let rest = Vec3::new(x, STUMP_HEIGHT + 0.012, z);
        let (p, spin) = match broken {
            Some((since, _)) => {
                let s = since.max(0.0);
                let v = Vec3::new(if i == 0 { -1.4 } else { 1.1 }, 3.2 - 0.6 * i as f32, -2.4);
                let mut p = rest + v * s + Vec3::Y * (-4.9 * s * s);
                p.y = p.y.max(0.012);
                (p, s * 14.0)
            }
            None => (rest, 0.0),
        };
        out.push(
            Instance {
                model: Mat4::from_scale_rotation_translation(
                    Vec3::new(0.022, 0.11, 0.022),
                    Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
                        * Quat::from_rotation_x(spin),
                    p,
                ),
                ..Instance::new(Shape::Cylinder, Vec3::ZERO, Vec3::ONE, 0.0, STUMP)
            }
            .with_material(Material::Wood),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bat_frame_is_right_handed_whatever_the_face() {
        let pose = BatPose {
            grip: Vec3::new(0.0, 0.8, 1.0),
            along: Vec3::new(0.1, -0.9, 0.3),
            face: Vec3::new(0.2, 0.3, 1.0),
        };
        let [x, y, z] = pose.frame();
        assert!(x.cross(y).abs_diff_eq(z, 1e-5));
        assert!(y.dot(z).abs() < 1e-5);
        // The toe ends about 0.7 below the grip along it.
        let blade = bat(&pose, false)[1];
        let toe = blade.model.transform_point3(Vec3::new(0.0, 0.5, 0.0));
        assert!((toe.distance(pose.grip) - 0.69).abs() < 0.02, "{toe}");
    }

    #[test]
    fn a_struck_wicket_leans_back_and_loses_its_bails() {
        let standing = wicket(0.0, None);
        let broken = wicket(0.0, Some((0.3, 0.0)));
        let top = |i: &Instance| i.model.transform_point3(Vec3::Y * 0.5);
        assert!(top(&broken[1]).z < top(&standing[1]).z - 0.2);
        assert!(top(&broken[3]).distance(top(&standing[3])) > 0.3);
    }
}
