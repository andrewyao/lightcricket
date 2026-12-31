//! The ground's measurements, in metres. Y is up and the ground is y = 0.
//! The striker's stumps stand at z = 0, the bowler's at `PITCH`, and the
//! striker faces +Z, down the pitch. +X is the striker's screen left.

use glam::{Vec2, Vec3};

/// Stumps to stumps.
pub const PITCH: f32 = 20.12;
/// Halfway down the pitch: the middle of the ground.
pub const MID: f32 = PITCH / 2.0;
/// The popping crease stands this far in front of each set of stumps.
pub const POPPING: f32 = 1.22;
/// Half the pitch's width.
pub const PITCH_HALF_WIDTH: f32 = 1.525;
/// The stumps' height, and half the wicket's width.
pub const STUMP_HEIGHT: f32 = 0.711;
pub const WICKET_HALF: f32 = 0.1143;
/// The rope's distance from the middle of the ground.
pub const ROPE: f32 = 65.0;

/// The boards stand this far from the middle, this high.
pub const BOARDS: f32 = ROPE + 3.0;
pub const BOARD_HEIGHT: f32 = 0.9;
/// The face of the sight screen at each end, from the middle, and its
/// width and height.
pub const SCREENS: f32 = 71.0;
pub const SCREEN_SIZE: Vec2 = Vec2::new(26.0, 12.4);
/// The stands start here, behind a parapet this high.
pub const STANDS: f32 = ROPE + 12.0;
pub const PARAPET: f32 = 2.0;
/// The lower tier: how high its front is, how deep it goes, and how far it
/// climbs over that.
pub const TIER_LIFT: f32 = 1.3;
pub const TIER_DEPTH: f32 = 14.0;
pub const TIER_RISE: f32 = 7.3;
/// The upper tier, from here.
pub const UPPER: f32 = 88.0;
pub const UPPER_LIFT: f32 = 12.2;
pub const UPPER_DEPTH: f32 = 17.5;
pub const UPPER_RISE: f32 = 11.8;
/// Half the thickness of a tier, up from the middle of its slab.
const TIER_HALF: f32 = 0.45;

/// How high the seats are `out` metres from the middle, for a ball coming
/// down on them from `y`: the lower tier's, or the upper one's.
pub fn seats(out: f32, y: f32) -> Option<f32> {
    let tier = |from: f32, lift: f32, depth: f32, rise: f32| {
        (from..=from + depth)
            .contains(&out)
            .then(|| lift + (out - from) * rise / depth + TIER_HALF)
    };
    tier(UPPER, UPPER_LIFT, UPPER_DEPTH, UPPER_RISE)
        .filter(|&top| y > top - 1.5)
        .or_else(|| tier(STANDS, TIER_LIFT, TIER_DEPTH, TIER_RISE))
}

/// The ring marked on the grass: this far from the nearest point of the
/// pitch, stumps to stumps.
pub const RING: f32 = 27.432;

/// Whether `p` is over the ground inside the ring.
pub fn in_ring(p: Vec3) -> bool {
    Vec2::new(p.x, p.z - p.z.clamp(0.0, PITCH)).length() <= RING
}

/// The middle of the ground on the ground plane (x, z).
pub const CENTRE: Vec2 = Vec2::new(0.0, MID);

/// How far `p` lies from the middle of the ground, along the ground.
pub fn from_centre(p: Vec3) -> f32 {
    Vec2::new(p.x, p.z).distance(CENTRE)
}

/// Whether `p` lies on the pitch strip rather than the outfield.
pub fn on_pitch(p: Vec3) -> bool {
    p.x.abs() <= PITCH_HALF_WIDTH && (-1.5..=PITCH + 1.5).contains(&p.z)
}
