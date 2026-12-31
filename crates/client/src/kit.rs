//! The game's things, built from lightrender's shapes: bat, ball, and
//! stumps.

use glam::{Mat4, Quat, Vec3};
use lightrender::{Instance, Material, Shape};

use art::surface;
use game::ball::RADIUS;
use game::ground::{STUMP_HEIGHT, WICKET_HALF};
use game::stance::Hand;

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
    /// This, `u` of the way to `to`.
    pub fn toward(&self, to: &BatPose, u: f32) -> BatPose {
        BatPose {
            grip: self.grip.lerp(to.grip, u),
            along: self
                .along
                .normalize_or(Vec3::NEG_Y)
                .lerp(to.along.normalize_or(Vec3::NEG_Y), u)
                .normalize_or(to.along),
            face: self.face.lerp(to.face, u).normalize_or(to.face),
        }
    }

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
        (self.grip - along * 0.047, self.grip + along * 0.047)
    }

    /// Where a `hand`ed batter's left hand holds it, then the right: a
    /// right-hander's left is on top.
    pub fn held(&self, hand: Hand) -> [Vec3; 2] {
        let (top, bottom) = self.hands();
        match hand {
            Hand::Right => [top, bottom],
            Hand::Left => [bottom, top],
        }
    }
}

const WILLOW: [f32; 3] = [0.86, 0.73, 0.52];
const GRIP: [f32; 3] = [0.1, 0.1, 0.12];
const NAVY: [f32; 3] = [0.035, 0.085, 0.22];

/// From between the hands to the bat's toe, and back to the handle's top:
/// 96.5 cm in all, the longest the laws allow.
pub const TOE: f32 = 0.85;
const TOP: f32 = 0.115;
/// Where the blade's shoulders are, from between the hands.
const SHOULDER: f32 = 0.24;

/// A bat.
pub fn bat(pose: &BatPose) -> Vec<Instance> {
    let f = pose.frame();
    let [_, along, face] = f;
    let at = |u: f32, back: f32| pose.grip + along * u - face * back;
    vec![
        oriented(
            Shape::Cylinder,
            at((SHOULDER + 0.03 - TOP) / 2.0, 0.0),
            f,
            Vec3::new(0.036, SHOULDER + 0.03 + TOP, 0.036),
            GRIP,
            Material::Fabric,
        ),
        oriented(
            Shape::Rounded,
            at((SHOULDER + TOE) / 2.0, 0.0),
            f,
            Vec3::new(0.108, TOE - SHOULDER, 0.04),
            WILLOW,
            Material::Plain,
        )
        .with_surface(surface::WILLOW),
        // The back swells toward the toe, to a spine down its middle.
        oriented(
            Shape::Rounded,
            at((SHOULDER + TOE) / 2.0 + 0.04, 0.016),
            f,
            Vec3::new(0.088, TOE - SHOULDER - 0.12, 0.034),
            WILLOW,
            Material::Plain,
        )
        .with_surface(surface::WILLOW),
        oriented(
            Shape::Rounded,
            at((SHOULDER + TOE) / 2.0 + 0.03, 0.026),
            f,
            Vec3::new(0.046, TOE - SHOULDER - 0.1, 0.036),
            WILLOW,
            Material::Plain,
        )
        .with_surface(surface::WILLOW),
        // A maker's sticker on the face.
        oriented(
            Shape::Box,
            at(SHOULDER + 0.2, -0.021),
            f,
            Vec3::new(0.09, 0.16, 0.002),
            NAVY,
            Material::Plain,
        )
        .with_surface(surface::DECAL),
        oriented(
            Shape::Rounded,
            // Over the end of the wood, not level with it.
            at(TOE - 0.004, 0.0),
            f,
            Vec3::new(0.11, 0.016, 0.043),
            NAVY,
            Material::Plain,
        ),
    ]
}

/// The ball at `p`, a touch larger than life so it reads at 20 metres.
/// How big the ball is drawn, from its middle.
pub const BALL_DRAWN: f32 = RADIUS * 1.2;

pub fn ball(p: Vec3) -> Instance {
    Instance::new(
        Shape::Sphere,
        p,
        Vec3::splat(BALL_DRAWN * 2.0),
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
        // The toe ends `TOE` below the grip along it.
        let blade = bat(&pose)[1];
        let toe = blade.model.transform_point3(Vec3::new(0.0, 0.5, 0.0));
        assert!((toe.distance(pose.grip) - TOE).abs() < 0.02, "{toe}");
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
