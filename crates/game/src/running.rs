//! Running between the wickets, and the throw that may run a batter out.
//!
//! The batters go by themselves for a run that is sure, and turn down one that
//! can't be made; the player calls those between. The throw is settled as the ball is hit, luck
//! and all, and does not depend on the calls: what they make of it follows
//! from them alone, so that calling again never draws again.

use glam::Vec3;

use crate::ground::{PITCH, STUMP_HEIGHT};
use crate::rand::Rng;

/// An end of the pitch, by whose stumps are there as the ball is bowled.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum End {
    Striker,
    Bowler,
}

impl End {
    /// Where its stumps stand.
    pub fn z(self) -> f32 {
        match self {
            End::Striker => 0.0,
            End::Bowler => PITCH,
        }
    }
}

/// How a throw comes in.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Onto the stumps.
    Direct,
    /// To the keeper or the bowler standing over them, who breaks them.
    Taken,
    /// Past them all. Somebody backs it up: nobody runs on it.
    Wild,
}

/// The ball picked up in the field and thrown in.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Throw {
    /// From the hand.
    pub from: Vec3,
    pub released: f32,
    pub end: End,
    /// When it gets to the stumps, or by them.
    pub arrives: f32,
    pub aim: Aim,
    /// How far across it comes in, for a wild one.
    pub wide: f32,
}

/// Metres a second a throw comes in at, from the best side.
const THROW: f32 = 29.0;
/// Seconds to gather the ball and throw: one straight at a fielder is taken
/// cleanly and thrown at once; for one they ran or dived for, more for each
/// metre, up to the last.
const GATHER: f32 = 0.8;
const GATHER_PER_METRE: f32 = 0.06;
const GATHER_MOST: f32 = 1.4;
/// How high the hand lets go of it.
const HAND: f32 = 1.85;
/// Seconds from taking a throw to the wicket being down, and for one that
/// goes by to be stopped.
const BREAK: f32 = 0.35;
const BACKED_UP: f32 = 0.9;
/// How far past the stumps it has gone by then.
const PAST: f32 = 5.0;

/// How far off line the best side throws, in radians, as a standard deviation.
const STRAY: f32 = 0.025;
/// The stumps as wide as they are to be hit, with half a ball either side:
/// all three from up or down the pitch, and one behind another from square.
const THREE: f32 = 0.30;
const ONE: f32 = 0.11;
/// The share of throws on line that are not too high.
const LOW_ENOUGH: f32 = 0.9;

/// The chance that a throw from `p` hits the stumps at `end`: less from
/// further off, where they look smaller, and from square, where they are
/// narrow.
pub fn hits(p: Vec3, end: End, hands: f32) -> f32 {
    let off = (p - Vec3::Z * end.z()).with_y(0.0);
    let way = off.normalize_or(Vec3::Z);
    let wide = THREE * way.z.abs() + ONE * way.x.abs();
    let stray = STRAY * (2.0 - hands) * off.length().max(0.5);
    // Near enough the share of a normal spread within half of `wide`.
    let x = wide / 2.0 / stray;
    LOW_ENOUGH * (1.0 - (-2.0 / std::f32::consts::PI * x * x).exp()).sqrt()
}

/// The throw by the fielder who has the ball at `p` at `at`, having gone
/// `moved` metres for it: to the nearer end. `over` says at which end's
/// stumps the thrower would otherwise be the one to take it. `pace` and
/// `hands` are how good the side is (see `fielding::Skill`).
pub fn throw_in(
    p: Vec3,
    at: f32,
    moved: f32,
    over: Option<End>,
    (pace, hands): (f32, f32),
    rng: &mut Rng,
) -> Throw {
    let far = |end: End| p.with_y(0.0).distance(Vec3::Z * end.z());
    let end = if far(End::Striker) <= far(End::Bowler) {
        End::Striker
    } else {
        End::Bowler
    };
    let dist = far(end);
    let released = at + (GATHER + GATHER_PER_METRE * moved).min(GATHER_MOST);
    let direct = hits(p, end, hands);
    // One that misses may be too wide to take, more often from far out.
    let wild = (1.0 - direct) * (0.08 + 0.006 * dist) * (2.0 - hands);
    let draw = rng.unit();
    let wide = rng.range(0.35, 0.8) * if rng.chance(0.5) { 1.0 } else { -1.0 };
    let aim = if draw < direct {
        Aim::Direct
    } else if draw < direct + wild || over == Some(end) {
        // With nobody at the stumps, a miss goes by.
        Aim::Wild
    } else {
        Aim::Taken
    };
    Throw {
        from: Vec3::new(p.x, HAND, p.z),
        released,
        end,
        arrives: released + (dist / (THROW * pace)).max(0.15),
        aim,
        wide,
    }
}

impl Throw {
    /// When the wicket is down, if a batter is out of their ground, or a
    /// wild one is stopped: nothing more can be run.
    pub fn done(&self) -> f32 {
        self.arrives
            + match self.aim {
                Aim::Direct => 0.0,
                Aim::Taken => BREAK,
                Aim::Wild => BACKED_UP,
            }
    }

    /// Where it comes in at the stumps.
    pub fn to(&self) -> Vec3 {
        let across = match self.aim {
            Aim::Wild => self.wide,
            _ => 0.0,
        };
        let high = match self.aim {
            Aim::Direct => STUMP_HEIGHT * 0.7,
            _ => STUMP_HEIGHT + 0.12,
        };
        Vec3::new(across, high, self.end.z())
    }

    /// Where the ball is at `t`, once released.
    pub fn at(&self, t: f32) -> Vec3 {
        let to = self.to();
        let time = self.arrives - self.released;
        let u = ((t - self.released) / time).clamp(0.0, 1.0);
        let since = (t - self.arrives).max(0.0);
        let arc = 4.9 * time * time * u * (1.0 - u);
        let along = (to - self.from).with_y(0.0).normalize_or(Vec3::X);
        let on = match self.aim {
            // Off the stumps it drops dead; taken, it stays in the hands.
            Aim::Direct => along * 0.35 * (1.0 - (-3.0 * since).exp()),
            Aim::Taken => Vec3::ZERO,
            Aim::Wild => along * PAST * (since / BACKED_UP).min(1.0),
        };
        let p = self.from.lerp(to, u) + Vec3::Y * arc + on;
        let drop = match self.aim {
            Aim::Taken => 0.0,
            _ => 4.9 * since * since,
        };
        p.with_y((p.y - drop).max(crate::ball::RADIUS))
    }
}

/// One run: both batters crossing, from when they set off until they are in.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Leg {
    pub start: f32,
    pub end: f32,
}

impl Leg {
    /// When they cross. From then on the next can be called.
    pub fn halfway(&self) -> f32 {
        0.5 * (self.start + self.end)
    }
}

/// Seconds for a run from a standing start, and for one turned for, in pads
/// and carrying a bat: two in 6.1 s, as professional men are timed at, and
/// three in about 9.
const FIRST: f32 = 3.1;
const TURNED: f32 = 3.0;

/// The runs set off on for `calls`, in order, each made before `over`.
pub fn legs(over: f32, calls: &[f32]) -> Vec<Leg> {
    let mut out: Vec<Leg> = Vec::new();
    for &call in calls.iter().filter(|&&c| c < over) {
        let (start, takes) = match out.last() {
            None => (call, FIRST),
            Some(last) if call < last.halfway() => continue,
            Some(last) if call <= last.end => (last.end, TURNED),
            Some(_) => (call, FIRST),
        };
        if start < over {
            out.push(Leg {
                start,
                end: start + takes,
            });
        }
    }
    out
}

/// What the other batter says to one more run.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Judgement {
    /// Safe, however well it is thrown: they go without being told.
    Yes,
    /// Close: they go if the player calls once.
    Wait,
    /// Run out by any throw at the stumps: they go only if the player calls
    /// twice.
    No,
}

impl Judgement {
    /// Whether they run with the player having called `calls` times. Each call
    /// counts one, on top of what the other batter's answer does.
    pub fn runs(self, calls: i8) -> bool {
        let answer = match self {
            Judgement::Yes => 2,
            Judgement::Wait => 0,
            Judgement::No => -1,
        };
        answer + calls > 0
    }
}

/// Seconds a sure run leaves to spare of the throw.
const SURE: f32 = 0.5;
/// Seconds the throw has to beat a run by for them to turn it down.
const BEATEN: f32 = 1.0;
/// Seconds after the hit the batters set off on one.
pub const PROMPT: f32 = 0.35;

/// When a run after `legs`, called at `t`, would be in.
fn next_in(legs: &[Leg], t: f32) -> f32 {
    match legs.last() {
        Some(last) if t <= last.end => last.end + TURNED,
        _ => t + FIRST,
    }
}

/// What to make of a run after `legs`, if called at `t`. It goes by when the
/// throw gets there and not by its aim, which nobody can know.
pub fn judge(throw: &Throw, legs: &[Leg], t: f32) -> Judgement {
    let spare = throw.arrives - next_in(legs, t);
    if spare >= SURE {
        Judgement::Yes
    } else if spare >= -BEATEN {
        Judgement::Wait
    } else {
        Judgement::No
    }
}

/// What the batters made of a throw.
#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    pub legs: Vec<Leg>,
    /// Runs made good.
    pub runs: u8,
    /// Whether one was short of their ground as the wicket went down.
    pub out: bool,
    /// When the ball is dead.
    pub dead: f32,
}

/// What `calls` make of `throw`. With nobody running as it is let go the ball
/// is dead: no one would set off then.
pub fn ran(throw: &Throw, calls: &[f32]) -> Ran {
    if calls.first().is_none_or(|&c| c >= throw.released) {
        return Ran {
            legs: Vec::new(),
            runs: 0,
            out: false,
            dead: throw.released,
        };
    }
    let done = throw.done();
    let legs = legs(done, calls);
    let last = legs.last().map_or(0.0, |l| l.end);
    let out = throw.aim != Aim::Wild && last > done;
    let made = legs.iter().filter(|l| !out || l.end <= done).count();
    Ran {
        runs: made as u8,
        out,
        dead: done.max(if out { 0.0 } else { last }),
        legs,
    }
}

/// The calls of a careful batter who sees the ball hit at `hit`: the sure
/// ones, and of the close ones, the first `react` seconds after the hit, those
/// that would be in `margin` seconds before the throw.
pub fn careful(throw: &Throw, hit: f32, react: f32, margin: f32) -> Vec<f32> {
    let mut calls = Vec::new();
    loop {
        let run = legs(f32::INFINITY, &calls);
        let soonest = run.last().map_or(hit + PROMPT, |l| l.halfway() + 0.01);
        if judge(throw, &run, soonest) == Judgement::Yes {
            calls.push(soonest);
            continue;
        }
        let at = if run.is_empty() { hit + react } else { soonest };
        let close = judge(throw, &run, at) != Judgement::No;
        if !close || next_in(&run, at) + margin > throw.arrives {
            return calls;
        }
        calls.push(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn throw(arrives: f32, aim: Aim) -> Throw {
        Throw {
            from: Vec3::new(30.0, HAND, 8.0),
            released: arrives - 1.0,
            end: End::Striker,
            arrives,
            aim,
            wide: 0.5,
        }
    }

    #[test]
    fn no_call_is_no_run_and_each_call_one_more() {
        let t = throw(12.0, Aim::Direct);
        assert_eq!(ran(&t, &[]).runs, 0);
        assert_eq!(ran(&t, &[1.0]).runs, 1);
        assert_eq!(ran(&t, &[1.0, 3.0]).runs, 2);
        assert_eq!(ran(&t, &[1.0, 3.0, 6.5]).runs, 3);
        assert!(!ran(&t, &[1.0, 3.0, 6.5]).out);
    }

    #[test]
    fn a_call_before_the_batters_cross_is_not_another_run() {
        let t = throw(12.0, Aim::Direct);
        assert_eq!(ran(&t, &[1.0, 1.1, 1.2]).legs.len(), 1);
    }

    #[test]
    fn the_next_run_waits_for_the_last_and_loses_no_time_if_called_in_it() {
        let run = legs(20.0, &[1.0, 3.0]);
        assert_eq!(run[1].start, run[0].end);
        assert!((run[1].end - run[1].start) < (run[0].end - run[0].start));
        let late = legs(20.0, &[1.0, 6.0]);
        assert_eq!(late[1].start, 6.0);
    }

    #[test]
    fn a_batter_short_of_the_crease_is_out_and_keeps_the_runs_made() {
        for aim in [Aim::Direct, Aim::Taken] {
            let r = ran(&throw(5.0, aim), &[1.0, 3.0]);
            assert!(r.out, "{aim:?}");
            assert_eq!(r.runs, 1);
        }
        // The same calls and a wild throw: both runs.
        let r = ran(&throw(5.0, Aim::Wild), &[1.0, 3.0]);
        assert!(!r.out);
        assert_eq!(r.runs, 2);
        assert_eq!(r.dead, r.legs[1].end, "dead once they are in");
    }

    #[test]
    fn nothing_is_run_once_the_ball_is_back() {
        let t = throw(5.0, Aim::Taken);
        assert_eq!(ran(&t, &[t.done() + 0.01]).legs.len(), 0);
        // Nor a first run as it is thrown.
        let r = ran(&t, &[t.released + 0.01]);
        assert_eq!((r.legs.len(), r.dead), (0, t.released));
    }

    #[test]
    fn a_careful_batter_is_never_run_out() {
        let mut rng = Rng::new(3);
        let mut runs = [0; 5];
        for _ in 0..500 {
            let p = Vec3::new(rng.range(-60.0, 60.0), 0.1, rng.range(-40.0, 60.0));
            let t = throw_in(p, 1.0 + p.length() / 14.0, 6.0, None, (1.0, 1.0), &mut rng);
            let r = ran(&t, &careful(&t, 1.0, 0.4, 0.2));
            assert!(!r.out, "{t:?}");
            runs[usize::from(r.runs)] += 1;
        }
        assert!(runs[..3].iter().all(|&n| n > 20), "{runs:?}");
    }

    #[test]
    fn a_sure_run_is_never_out_and_one_never_on_always_is() {
        for aim in [Aim::Direct, Aim::Taken] {
            let mut seen = [0; 3];
            for i in 0..400 {
                let t = throw(3.0 + i as f32 * 0.02, aim);
                for calls in [&[][..], &[1.0], &[1.0, 3.0]] {
                    let run = legs(t.done(), calls);
                    if run.len() < calls.len() || run.last().is_some_and(|l| l.end > t.arrives) {
                        continue;
                    }
                    let at = run.last().map_or(1.0, Leg::halfway);
                    let r = ran(&t, &[calls, &[at]].concat());
                    match judge(&t, &run, at) {
                        Judgement::Yes => assert!(!r.out && usize::from(r.runs) > run.len()),
                        // Or the ball is back before they can set off on it.
                        Judgement::No => assert!(r.out || r.legs == run, "{t:?} {calls:?}"),
                        Judgement::Wait => seen[1] += 1,
                    }
                    seen[0] += 1;
                    seen[2] += usize::from(r.out);
                }
            }
            assert!(seen.iter().all(|&n| n > 50), "{seen:?}");
        }
    }

    #[test]
    fn a_throw_hits_less_from_far_off_and_from_square() {
        let share = |p: Vec3, hands| {
            let mut rng = Rng::new(9);
            let hit = (0..4000)
                .filter(|_| throw_in(p, 1.0, 5.0, None, (1.0, hands), &mut rng).aim == Aim::Direct)
                .count();
            hit as f32 / 4000.0
        };
        // Down the pitch's line, from behind the striker, and square of them.
        for hands in [0.75, 1.0] {
            let straight = [8.0, 20.0, 50.0].map(|d| share(Vec3::NEG_Z * d, hands));
            let square = [8.0, 20.0, 50.0].map(|d| share(Vec3::X * d, hands));
            for (a, b) in straight.iter().zip(&square) {
                assert!(*a > b * 1.8, "{straight:?} {square:?}");
            }
            for s in [straight, square] {
                assert!(s[0] > 1.8 * s[1] && s[1] > 1.8 * s[2], "{s:?}");
            }
        }
        assert!((0.4..0.65).contains(&share(Vec3::NEG_Z * 8.0, 1.0)));
    }

    #[test]
    fn a_throw_flies_from_the_hand_to_the_stumps() {
        let mut rng = Rng::new(1);
        for seed in 0..60 {
            let p = Vec3::new(rng.range(-60.0, 60.0), 0.1, rng.range(-40.0, 60.0));
            let t = throw_in(p, 2.0, 3.0, None, (0.9, 0.9), &mut Rng::new(seed));
            assert_eq!(t.at(t.released), t.from);
            assert!(t.at(t.arrives).distance(t.to()) < 1e-3);
            let nearer = p.with_y(0.0).distance(Vec3::Z * t.end.z());
            for end in [End::Striker, End::Bowler] {
                assert!(nearer <= p.with_y(0.0).distance(Vec3::Z * end.z()) + 1e-3);
            }
            for i in 0..200 {
                let y = t.at(t.released + i as f32 * 0.02).y;
                assert!(y >= crate::ball::RADIUS, "{y}");
            }
        }
    }
}
