//! Movements keyed in Blender on a rig with the players' measurements
//! (`scripts/motions.py`), played back on them.

use glam::{Quat, Vec3};
use lightrender::figure::{self, Figure, Hands, Joint, Reach};

/// A movement as a table of poses, evenly apart. Each is where the hips are
/// across and ahead, how far they sink in leg lengths (under none, they rise
/// from where the clips stand them), the turn of the hips and
/// of the chest on them, the chest's lean, each wrist from its shoulder in arm
/// lengths, and each ankle in metres, left then right.
pub struct Track {
    /// When it starts, in seconds from its moment.
    from: f32,
    every: f32,
    frames: &'static [[f32; 18]],
}

include!("motion_tables.rs");

impl Track {
    /// The pose at `t`, held at either end.
    fn at(&self, t: f32) -> [f32; 18] {
        let last = self.frames.len() - 1;
        let k = ((t - self.from) / self.every).clamp(0.0, last as f32);
        let (a, b) = (k as usize, (k as usize + 1).min(last));
        let u = k - a as f32;
        std::array::from_fn(|i| self.frames[a][i] + (self.frames[b][i] - self.frames[a][i]) * u)
    }

    /// The same, over and over.
    fn round(&self, t: f32) -> [f32; 18] {
        let whole = self.every * (self.frames.len() - 1) as f32;
        self.at(self.from + t.rem_euclid(whole))
    }
}

/// Puts `f`, who stands still, `weight` of the way into `pose`. Their feet go
/// where it has them, whatever the gait had, and their body with the hips.
fn strike(f: &mut Figure, pose: [f32; 18], weight: f32) {
    let v = |k: usize| Vec3::new(pose[k], pose[k + 1], pose[k + 2]);
    let turn = Quat::from_rotation_y(f.yaw);
    let at = |j| figure::joint(f, j).map(|a| turn.inverse() * (Vec3::from(a.translation) - f.feet));
    let (Some(from), Some(knee), Some(ankle)) =
        (at(Joint::Hips), at(Joint::LeftKnee), at(Joint::LeftFoot))
    else {
        return;
    };
    let leg = from.distance(knee) + knee.distance(ankle);
    // A crouch only lowers them, so to stand taller the whole figure rises.
    let hips = Vec3::new(pose[0], (-pose[2]).max(0.0) * leg, pose[1]);
    let step = |j, to: Vec3| {
        let is = at(j)?;
        // Feet lie flat a little above the ground.
        let to = to - hips + from.with_y(FLAT);
        Some((to - is) / leg)
    };
    let feet = [step(Joint::LeftFoot, v(12)), step(Joint::RightFoot, v(15))];
    f.pose.hands = Hands::Reach(Reach {
        left: Some(v(6)),
        right: Some(v(9)),
        right_elbow: Vec3::new(-1.0, 0.1, -0.35),
        crouch: pose[2].max(0.0),
        hips: pose[3],
        twist: pose[4],
        lean: pose[5],
        feet,
        look: Some(0.0),
        weight,
        ..Reach::default()
    });
    f.feet += turn * hips * weight;
}

/// How high the ankle is with the foot on the ground, in metres.
const FLAT: f32 = 0.086;

/// `f` throwing, `since` its release. They end a stride on from where they
/// began.
pub fn throw(f: &mut Figure, since: f32) {
    strike(f, THROW.at(since), 1.0);
}

/// The arms and body of a right-arm bowler, `since` they let go.
pub fn follow_through(since: f32) -> Reach {
    let pose = FOLLOW.at(since);
    let v = |k: usize| Vec3::new(pose[k], pose[k + 1], pose[k + 2]);
    Reach {
        left: Some(v(6)),
        right: Some(v(9)),
        twist: pose[4],
        lean: pose[5],
        look: Some(0.0),
        ..Reach::default()
    }
}

/// `f` waiting as an umpire does.
pub fn umpire(f: &mut Figure, t: f32) {
    strike(f, UMPIRE.round(t), 1.0);
}

/// `f` standing with their legs at ease, their arms as they were.
pub fn stand(f: &mut Figure, t: f32) {
    ease(f, t, 1.0);
    if let Hands::Reach(reach) = &mut f.pose.hands {
        (reach.left, reach.right) = (None, None);
    }
}

/// `f` at ease between balls, `weight` of it.
pub fn ease(f: &mut Figure, t: f32, weight: f32) {
    strike(f, EASE.round(t), weight);
}
