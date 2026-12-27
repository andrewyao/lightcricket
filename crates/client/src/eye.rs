//! The player as a camera sees them: a webcam on the game's own computer.
//! First they copy a few poses, which say where their middle is and how far
//! a full step of theirs goes; then stepping about moves the batter about
//! the crease. Places are in metres from the camera: x toward the player's
//! own right, y up, z out from the camera to them.

use game::stance::{ACROSS_MOST, FORWARD_RANGE};
use glam::{Vec2, Vec3};

/// Where the player was at one moment, on the page's clock in seconds. What
/// is out of the picture is `None`. Pairs are their own left, then right.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub at: f64,
    pub shoulders: [Option<Vec3>; 2],
    pub wrists: [Option<Vec3>; 2],
}

impl Seen {
    /// Where they stand: across, and out from the camera. Between the
    /// shoulders, which stay in the picture longest.
    fn stands(&self) -> Option<Vec2> {
        let [l, r] = self.both(self.shoulders)?;
        let mid = (l + r) / 2.0;
        Some(Vec2::new(mid.x, mid.z))
    }

    fn both(&self, pair: [Option<Vec3>; 2]) -> Option<[Vec3; 2]> {
        Some([pair[0]?, pair[1]?])
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Way {
    Forward,
    Back,
    Left,
    Right,
}

impl Way {
    /// One metre this way, as `Seen::stands` has it.
    fn unit(self) -> Vec2 {
        match self {
            Way::Forward => Vec2::NEG_Y,
            Way::Back => Vec2::Y,
            Way::Left => Vec2::NEG_X,
            Way::Right => Vec2::X,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pose {
    Stand,
    ArmsOut,
    Step(Way),
    /// Back to the middle after a step.
    Middle,
}

const POSES: [Pose; 10] = [
    Pose::Stand,
    Pose::ArmsOut,
    Pose::Step(Way::Forward),
    Pose::Middle,
    Pose::Step(Way::Back),
    Pose::Middle,
    Pose::Step(Way::Left),
    Pose::Middle,
    Pose::Step(Way::Right),
    Pose::Middle,
];

impl Pose {
    pub fn asks(self) -> &'static str {
        match self {
            Pose::Stand => "Stand straight, facing the camera",
            Pose::ArmsOut => "Hold your arms out to the sides",
            Pose::Step(Way::Forward) => "Take a step forward",
            Pose::Step(Way::Back) => "Take a step back",
            Pose::Step(Way::Left) => "Take a step left",
            Pose::Step(Way::Right) => "Take a step right",
            Pose::Middle => "Now back to the middle",
        }
    }

    /// What the page calls its picture of it.
    pub fn name(self) -> &'static str {
        match self {
            Pose::Stand => "stand",
            Pose::ArmsOut => "arms",
            Pose::Step(Way::Forward) => "forward",
            Pose::Step(Way::Back) => "back",
            Pose::Step(Way::Left) => "left",
            Pose::Step(Way::Right) => "right",
            Pose::Middle => "middle",
        }
    }
}

/// How long a pose is held, in seconds.
const HOLD: f64 = 1.0;
/// How far they may drift meanwhile, in metres, across and out: one camera
/// tells the distance less well.
const STILL: Vec2 = Vec2::new(0.04, 0.08);
/// A longer wait than this between looks, in seconds, begins the hold again.
const GAP: f64 = 0.5;
/// The least a step goes, in the player's own shoulder widths: some three
/// times what the distance wavers by while they stand still.
const LEAST_STEP: f32 = 0.3;
/// How near the middle counts as back there, as a share of the step.
const BACK: f32 = 0.5;
/// How far out past its shoulder each wrist goes with the arms out, and how
/// far up or down it may be, in shoulder widths.
const OUT: f32 = 1.0;
const LEVEL: f32 = 0.7;

/// The player measured: their middle, and how far each full step goes, in
/// the order forward, back, left, right.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Fit {
    middle: Vec2,
    steps: [f32; 4],
}

/// A pose being held: since when, from where, and the sum of the places
/// since.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Held {
    since: f64,
    last: f64,
    from: Vec2,
    sum: Vec2,
    looks: f32,
}

/// What came of a look at the player copying the poses.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Went {
    On,
    /// The pose was held: on to the next.
    Next,
    Done(Fit),
}

/// The poses being copied, one after another.
#[derive(Clone, Debug, PartialEq)]
pub struct Poses {
    at: usize,
    held: Option<Held>,
    advice: Option<&'static str>,
    width: f32,
    middle: Vec2,
    steps: Vec<f32>,
}

impl Default for Poses {
    fn default() -> Poses {
        Poses {
            at: 0,
            held: None,
            advice: None,
            width: 0.0,
            middle: Vec2::ZERO,
            steps: Vec::new(),
        }
    }
}

const UNSEEN: &str = "Step into the picture";
const HANDS: &str = "Step back until both your hands are in the picture";

impl Poses {
    pub fn pose(&self) -> Pose {
        POSES[self.at.min(POSES.len() - 1)]
    }

    /// Which step this is and of how many, the way back being part of it.
    pub fn count(&self) -> (usize, usize) {
        let asked = |p: &&Pose| **p != Pose::Middle;
        let all = POSES.iter().filter(asked).count();
        (POSES[..=self.at].iter().filter(asked).count(), all)
    }

    /// What to change, if the pose isn't right yet.
    pub fn advice(&self) -> Option<&'static str> {
        self.advice
    }

    /// How much of the hold is done, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.held
            .map_or(0.0, |h| ((h.last - h.since) / HOLD).min(1.0) as f32)
    }

    pub fn look(&mut self, seen: &Seen) -> Went {
        let place = match self.check(seen) {
            Ok(place) => place,
            Err(advice) => {
                self.held = None;
                self.advice = Some(advice);
                return Went::On;
            }
        };
        self.advice = None;
        let fresh = Held {
            since: seen.at,
            last: seen.at,
            from: place,
            sum: place,
            looks: 1.0,
        };
        let Some(h) = self.held.as_mut() else {
            self.held = Some(fresh);
            return Went::On;
        };
        let drift = (place - h.from).abs();
        if drift.cmpgt(STILL).any() || seen.at - h.last > GAP {
            *h = fresh;
            return Went::On;
        }
        h.last = seen.at;
        h.sum += place;
        h.looks += 1.0;
        if h.last - h.since < HOLD {
            return Went::On;
        }
        let place = h.sum / h.looks;
        self.held = None;
        self.take(place, seen)
    }

    /// Where they stand, if they are in the pose; else what to change.
    fn check(&self, seen: &Seen) -> Result<Vec2, &'static str> {
        let place = seen.stands().ok_or(UNSEEN)?;
        let shoulders = seen.both(seen.shoulders).ok_or(UNSEEN)?;
        let off = place - self.middle;
        match self.pose() {
            Pose::Stand => {
                let wrists = seen.both(seen.wrists).ok_or(HANDS)?;
                if wrists.iter().zip(shoulders).any(|(w, s)| w.y > s.y) {
                    return Err("Let your arms hang down");
                }
            }
            Pose::ArmsOut => {
                let wrists = seen.both(seen.wrists).ok_or(HANDS)?;
                let out = |i: usize, side: f32| {
                    let arm = wrists[i] - shoulders[i];
                    arm.x * side > OUT * self.width && arm.y.abs() < LEVEL * self.width
                };
                if !(out(0, -1.0) && out(1, 1.0)) {
                    return Err("Stretch both arms straight out, level with your shoulders");
                }
            }
            Pose::Step(way) => {
                let (along, least) = (off.dot(way.unit()), LEAST_STEP * self.width);
                let aside = off.perp_dot(way.unit()).abs();
                if -along > least || aside > least.max(along) {
                    return Err(match way {
                        Way::Forward => "The other way: toward the camera",
                        Way::Back => "The other way: away from the camera",
                        Way::Left => "The other way: to your left",
                        Way::Right => "The other way: to your right",
                    });
                }
                if along < least {
                    return Err("A little farther");
                }
            }
            Pose::Middle => {
                let step = self.steps.last().copied().unwrap_or(0.0);
                if off.length() > BACK * step {
                    return Err("Back to where you began");
                }
            }
        }
        Ok(place)
    }

    /// Takes in the pose held at `place`.
    fn take(&mut self, place: Vec2, seen: &Seen) -> Went {
        match self.pose() {
            Pose::Stand => {
                self.middle = place;
                if let Some([l, r]) = seen.both(seen.shoulders) {
                    self.width = l.distance(r);
                }
            }
            Pose::Step(way) => self.steps.push((place - self.middle).dot(way.unit())),
            Pose::ArmsOut | Pose::Middle => {}
        }
        if self.at + 1 < POSES.len() {
            self.at += 1;
            return Went::Next;
        }
        let mut steps = [0.0; 4];
        steps.copy_from_slice(&self.steps);
        Went::Done(Fit {
            middle: self.middle,
            steps,
        })
    }
}

/// The share of a full step the player can shift by and the batter not move.
const DEAD: f32 = 0.15;
/// How long the batter takes to follow, in seconds: longer is steadier.
const FOLLOW: f64 = 0.08;

/// How a step reads, for the player to check: metres to their right of the
/// middle, and toward the camera.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Off {
    pub right: f32,
    pub forward: f32,
}

impl Off {
    pub fn words(self) -> String {
        let one = |by: f32, more: &str, less: &str| {
            let cm = (by * 100.0).round();
            format!("{:.0} cm {}", cm.abs(), if cm < 0.0 { less } else { more })
        };
        format!(
            "{} · {}",
            one(self.right, "right", "left"),
            one(self.forward, "forward", "back")
        )
    }
}

/// The player at the crease, moving the batter as they step.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Stepping {
    fit: Fit,
    last: Option<(f64, Vec2)>,
}

impl Stepping {
    pub fn new(fit: Fit) -> Stepping {
        Stepping { fit, last: None }
    }

    /// Where the player was last seen, from their middle.
    pub fn off(&self) -> Option<Off> {
        let off = self.last?.1 - self.fit.middle;
        Some(Off {
            right: off.x,
            forward: -off.y,
        })
    }

    /// Where the batter stands for it, as `Stance` has it: across, + to the
    /// screen's left, and down the pitch.
    pub fn look(&mut self, seen: &Seen) -> Option<(f32, f32)> {
        let place = seen.stands()?;
        let place = match self.last {
            Some((at, was)) if seen.at - at < GAP => {
                let share = 1.0 - (-(seen.at - at).max(0.0) / FOLLOW).exp();
                was.lerp(place, share as f32)
            }
            _ => place,
        };
        self.last = Some((seen.at, place));
        let off = place - self.fit.middle;
        let [forward, back, left, right] = self.fit.steps;
        let share = |by: f32, step: f32| ((by / step - DEAD) / (1.0 - DEAD)).clamp(0.0, 1.0);
        let across = share(-off.x, left) - share(off.x, right);
        let (most_back, most_on) = FORWARD_RANGE;
        Some((
            across * ACROSS_MOST,
            share(-off.y, forward) * most_on + share(off.y, back) * most_back,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 20.0;

    /// Someone of a size, standing `x` to their right of the camera's line
    /// and `z` from it, wavering as a camera has them.
    struct Player {
        size: f32,
        t: f64,
        noise: bool,
    }

    #[derive(Copy, Clone, PartialEq)]
    enum Arms {
        Down,
        Out,
        Hidden,
    }

    impl Player {
        fn new(size: f32) -> Player {
            Player {
                size,
                t: 0.0,
                noise: true,
            }
        }

        fn seen(&mut self, x: f32, z: f32, arms: Arms) -> Seen {
            self.t += FRAME;
            let wave = if self.noise {
                (self.t * 37.0).sin() as f32
            } else {
                0.0
            };
            let at = |dx: f32, y: f32| {
                Some(Vec3::new(
                    x + dx * self.size + 0.003 * wave,
                    y * self.size,
                    z + 0.012 * wave,
                ))
            };
            let wrists = match arms {
                Arms::Down => [at(-0.2, -0.5), at(0.2, -0.5)],
                Arms::Out => [at(-0.65, 0.02), at(0.65, 0.02)],
                Arms::Hidden => [None; 2],
            };
            Seen {
                at: self.t,
                shoulders: [at(-0.16, 0.0), at(0.16, 0.0)],
                wrists,
            }
        }

        /// Holds there long enough to be taken, and says what came of it.
        fn holds(&mut self, p: &mut Poses, x: f32, z: f32, arms: Arms) -> Went {
            for _ in 0..30 {
                let went = p.look(&self.seen(x, z, arms));
                if went != Went::On {
                    return went;
                }
            }
            Went::On
        }

        /// Copies every pose, with steps this long.
        fn fits(&mut self, step: f32) -> Fit {
            let mut p = Poses::default();
            assert_eq!(self.holds(&mut p, 0.1, 2.0, Arms::Down), Went::Next);
            assert_eq!(self.holds(&mut p, 0.1, 2.0, Arms::Out), Went::Next);
            for (x, z) in [(0.0, -step), (0.0, step), (-step, 0.0), (step, 0.0)] {
                assert_eq!(self.holds(&mut p, 0.1 + x, 2.0 + z, Arms::Down), Went::Next);
                match self.holds(&mut p, 0.1, 2.0, Arms::Down) {
                    Went::Next => {}
                    Went::Done(fit) => return fit,
                    Went::On => panic!("not back: {:?}", p.advice()),
                }
            }
            panic!("never done");
        }
    }

    #[test]
    fn a_childs_and_an_adults_full_step_both_reach_the_edge() {
        for (size, step) in [(0.65, 0.2), (1.0, 0.5)] {
            let mut who = Player::new(size);
            let fit = who.fits(step);
            for (x, z, want) in [
                (0.0, 0.0, (0.0, 0.0)),
                (step, 0.0, (-ACROSS_MOST, 0.0)),
                (-step, 0.0, (ACROSS_MOST, 0.0)),
                (0.0, -step, (0.0, FORWARD_RANGE.1)),
                (0.0, step, (0.0, FORWARD_RANGE.0)),
            ] {
                let mut s = Stepping::new(fit);
                let mut got = (9.0, 9.0);
                for _ in 0..20 {
                    got = s.look(&who.seen(0.1 + x, 2.0 + z, Arms::Down)).unwrap();
                }
                let near = |a: f32, b: f32, most: f32| (a - b).abs() < 0.1 * most;
                assert!(
                    near(got.0, want.0, ACROSS_MOST) && near(got.1, want.1, FORWARD_RANGE.1),
                    "{size}: {got:?} not {want:?}"
                );
            }
        }
    }

    #[test]
    fn a_step_reads_as_the_player_made_it() {
        let mut who = Player::new(1.0);
        let mut s = Stepping::new(who.fits(0.4));
        who.noise = false;
        for _ in 0..40 {
            s.look(&who.seen(0.1 - 0.3, 2.0 - 0.2, Arms::Down));
        }
        assert_eq!(s.off().unwrap().words(), "30 cm left · 20 cm forward");
    }

    #[test]
    fn wavering_on_the_spot_does_not_move_the_batter() {
        let mut who = Player::new(1.0);
        let mut s = Stepping::new(who.fits(0.4));
        for _ in 0..100 {
            assert_eq!(s.look(&who.seen(0.1, 2.0, Arms::Down)), Some((0.0, 0.0)));
        }
    }

    #[test]
    fn hands_out_of_the_picture_are_asked_for_before_anything_else() {
        let (mut who, mut p) = (Player::new(1.0), Poses::default());
        assert_eq!(who.holds(&mut p, 0.0, 0.9, Arms::Hidden), Went::On);
        assert_eq!((p.pose(), p.advice()), (Pose::Stand, Some(HANDS)));
        assert_eq!(p.look(&Seen::default()), Went::On);
        assert_eq!(p.advice(), Some(UNSEEN));
        assert_eq!(who.holds(&mut p, 0.0, 2.0, Arms::Down), Went::Next);
        // Arms still down are not arms out.
        assert_eq!(who.holds(&mut p, 0.0, 2.0, Arms::Down), Went::On);
        assert!(p.advice().is_some());
    }

    #[test]
    fn a_step_too_small_or_the_wrong_way_is_asked_for_again() {
        let (mut who, mut p) = (Player::new(1.0), Poses::default());
        who.holds(&mut p, 0.0, 2.0, Arms::Down);
        who.holds(&mut p, 0.0, 2.0, Arms::Out);
        assert_eq!(p.pose(), Pose::Step(Way::Forward));
        for (x, z, says) in [
            (0.0, 1.95, "A little farther"),
            (0.0, 2.4, "The other way: toward the camera"),
            (0.4, 2.0, "The other way: toward the camera"),
        ] {
            assert_eq!(who.holds(&mut p, x, z, Arms::Down), Went::On);
            assert_eq!(p.advice(), Some(says), "{x} {z}");
        }
        assert_eq!(who.holds(&mut p, 0.0, 1.6, Arms::Down), Went::Next);
        // Not back yet.
        assert_eq!(who.holds(&mut p, 0.0, 1.65, Arms::Down), Went::On);
        assert_eq!(p.pose(), Pose::Middle);
    }

    #[test]
    fn a_pose_only_passed_through_is_not_taken() {
        let (mut who, mut p) = (Player::new(1.0), Poses::default());
        for k in 0..60 {
            let x = k as f32 * 0.03;
            assert_eq!(p.look(&who.seen(x, 2.0, Arms::Down)), Went::On);
        }
        assert_eq!(p.pose(), Pose::Stand);
    }

    #[test]
    fn a_player_out_of_the_picture_leaves_the_batter_where_they_are() {
        let mut who = Player::new(1.0);
        let mut s = Stepping::new(who.fits(0.4));
        assert_eq!(s.look(&Seen::default()), None);
    }
}
