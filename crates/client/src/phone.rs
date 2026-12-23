//! Bat with a phone: held like the bat's handle, its top where the blade
//! would be. A quick swing of it plays a stroke there and then, the way the
//! top of the phone went, timed from when it began to move.

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

use game::shot::{Key, Manner};
use game::stance::Hand;
use glam::{Quat, Vec3};

use crate::push::Swing;

/// What the phone said of itself at one moment: its orientation as the
/// browser's `deviceorientation` gives it, in degrees, and when, on the
/// page's clock: the phone is heard while the game is paused, too.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Reading {
    pub at: f64,
    pub alpha: f32,
    pub beta: f32,
    pub gamma: f32,
}

impl Reading {
    /// How the phone is held: x east, y north, z up. Its top is its own y,
    /// which the turn about its length (gamma) does not move.
    fn held(self) -> Quat {
        Quat::from_rotation_z(self.alpha.to_radians())
            * Quat::from_rotation_x(self.beta.to_radians())
            * Quat::from_rotation_y(self.gamma.to_radians())
    }
}

/// Turning slower than this, in radians a second, the phone is still.
const STIR: f32 = 1.5;
/// Turning faster, it is swung.
const QUICK: f32 = 5.0;
/// A swing never faster than this is a soft one.
const GENTLE: f32 = 7.0;
/// One at least this fast, flat to leg, is swung hard.
const HARD: f32 = 10.0;
/// How hard the bat is swung, by how fast the phone was, in radians a
/// second. A flick of the wrist is a full stroke, and nothing is gained past
/// it: a phone swung as hard as a bat ends up on the floor.
const POWER: [(f32, f32); 4] = [(GENTLE, 0.8), (10.0, 1.0), (TOO_HARD, 1.0), (22.0, 1.2)];
/// Faster than this, the player is told to go easy.
const TOO_HARD: f32 = 16.0;
/// The time a swing's pace for power is taken over, in seconds: from one
/// reading to the next, a late one looks like a jump.
const STEADY: f64 = 0.04;
/// Degrees the phone turns about its length in any swing, and is not meant.
const ROLLS: f32 = 20.0;
/// The most the face turns, in degrees.
const MOST_TURNED: f32 = 25.0;
/// The least a swing turns the phone, in radians, to count: a shake is not
/// a stroke.
const LEAST: f32 = 0.5;
/// How long a swing has to show its way, in seconds; and how long until it
/// is told of as it looks so far, so that the bat can start down. One whose
/// way is plain is told of as soon as it has turned enough to count.
const DECIDE: f64 = 0.18;
const EARLY: f64 = 0.09;
/// Degrees round from straight within which a swing is plainly a drive, and
/// past which it is plainly a pull or a cut. Between, it may be either: they
/// begin by coming down, as a drive does.
const PLAIN: (i16, i16) = (15, 60);
/// How far the top must rise from its lowest, as a swing ends, for the
/// ball to be lifted.
const RISE: f32 = 0.3;
/// Degrees round to leg past which a hard swing goes flat.
const FLAT: f32 = 35.0;
/// How long the phone must be still after a swing before the next.
const REST: f64 = 0.25;
/// The oldest reading kept, in seconds.
const KEPT: f64 = 0.5;
/// A reading older than this says nothing of where the bat is now.
const STALE: f64 = 0.5;
/// How far across a swing goes for its length up and down, at most, to be
/// upright: a pull or a cut goes farther.
const UPRIGHT: f32 = 0.5;
/// The most a swing turns round from straight, in degrees.
const WIDEST: f32 = 105.0;

/// A stroke the phone swung.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Struck {
    pub swing: Swing,
    pub soft: bool,
    pub how: Manner,
    /// Whether it was swung harder than a phone should be.
    pub too_hard: bool,
    /// Whether the swing is through. One told of early is told of again,
    /// timed the same, once it is.
    pub settled: bool,
}

impl Struck {
    /// Whether it plainly goes the way it looks to so far.
    fn plain(&self) -> bool {
        let round = self.swing.key.left().map_or(0, i16::abs);
        round <= PLAIN.0 || round >= PLAIN.1
    }
}

/// A swing being made: where the top began, when, its fastest from one
/// reading to the next and over `STEADY`, and the lowest the top has been.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Making {
    from: Vec3,
    at: f64,
    peak: f32,
    pace: f32,
    lowest: f32,
    told: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phone {
    /// Level, toward the screen: where the phone was pointed when aimed.
    straight: Option<Vec3>,
    been: VecDeque<Point>,
    making: Option<Making>,
    /// Whether a swing has just been played, and the phone not yet still.
    tired: bool,
    /// When the phone was last turning.
    stirred: f64,
}

/// Radians a second the top turned from `a` to `b`.
fn speed(a: Point, b: Point) -> f32 {
    let dt = (b.at - a.at) as f32;
    if dt <= 0.0 {
        return 0.0;
    }
    a.tip.angle_between(b.tip) / dt
}

/// Where the top pointed at one moment.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Point {
    at: f64,
    tip: Vec3,
    held: Quat,
    /// Whether it came here being lifted, not swung.
    lifted: bool,
}

/// Whether the top, last seen in `been`, is being lifted on its way to
/// `tip`: upright, back or up the front, and on from there until it turns
/// round or comes down in front. A stroke begins by going round, by coming
/// down, or from behind the head over the top.
fn lifting(been: &VecDeque<Point>, tip: Vec3, straight: Vec3) -> bool {
    let Some(last) = been.back() else {
        return false;
    };
    let went = tip - last.tip;
    let ahead = went.dot(straight);
    let across = went.dot(Vec3::Z.cross(straight));
    let upright = ahead.hypot(went.z) > across.abs();
    let in_front = tip.dot(straight) > 0.0;
    let begins = upright
        && if ahead < 0.0 {
            went.z > 0.0 || tip.z < 0.0
        } else {
            went.z > 0.0 && in_front
        };
    let goes_on = last.lifted
        && (ahead < 0.0 || went.z > 0.0)
        && been
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|before| (last.tip - before.tip).dot(went) > 0.0);
    begins || goes_on
}

/// How hard a swing of this `pace` is, as a share of a full stroke.
fn power(pace: f32) -> f32 {
    let mut power = POWER[0].1;
    for w in POWER.windows(2) {
        let ((from, least), (to, most)) = (w[0], w[1]);
        power += ((pace - from) / (to - from)).clamp(0.0, 1.0) * (most - least);
    }
    power
}

/// Radians the phone turned about its own length from `a` to `b`.
fn rolled(a: Point, b: Point) -> f32 {
    let turn = a.held.inverse() * b.held;
    let angle = 2.0 * turn.y.atan2(turn.w);
    // The same turn, the short way round.
    (angle + PI).rem_euclid(TAU) - PI
}

impl Phone {
    /// Takes where the phone points now as straight at the screen. It must
    /// point somewhere level enough to tell.
    pub fn aim(&mut self) -> bool {
        let Some(Point { tip, .. }) = self.been.back() else {
            return false;
        };
        let level = Vec3::new(tip.x, tip.y, 0.0);
        if level.length() < 0.3 {
            return false;
        }
        self.straight = Some(level.normalize());
        true
    }

    pub fn aimed(&self) -> bool {
        self.straight.is_some()
    }

    /// Which way was taken as straight at the screen.
    pub fn straight(&self) -> Option<Vec3> {
        self.straight
    }

    /// The phone aimed `straight` at the screen, to play a recording to.
    pub fn aimed_at(straight: Vec3) -> Phone {
        Phone {
            straight: Some(straight),
            ..Phone::default()
        }
    }

    /// How far up the bat is held, 0 to 1, if the phone has said lately.
    pub fn lift(&self, now: f64) -> Option<f32> {
        let Point { at, tip, .. } = *self.been.back()?;
        (self.aimed() && now - at < STALE).then(|| ((tip.z + 0.3) / 1.2).clamp(0.0, 1.0))
    }

    /// Takes in `r`, and says what it swings, if it shows the way of a swing
    /// or ends one, for a `hand`ed batter.
    pub fn read(&mut self, r: Reading, hand: Hand) -> Option<Struck> {
        if self.been.back().is_some_and(|p| p.at >= r.at) {
            return None;
        }
        let held = r.held();
        let tip = held * Vec3::Y;
        let now = Point {
            at: r.at,
            tip,
            held,
            lifted: self
                .straight
                .is_some_and(|straight| lifting(&self.been, tip, straight)),
        };
        let last = self.been.back().copied();
        self.been.push_back(now);
        while self.been.front().is_some_and(|p| p.at < r.at - KEPT) {
            self.been.pop_front();
        }
        let straight = self.straight?;
        let fast = last.map_or(0.0, |l| speed(l, now));
        if fast >= STIR {
            self.stirred = r.at;
        } else if self.tired && r.at - self.stirred >= REST {
            self.tired = false;
        }
        if let Some(m) = self.making.as_mut() {
            let before = self.been.iter().rev().find(|p| r.at - p.at >= STEADY);
            m.pace = m.pace.max(before.map_or(0.0, |b| speed(*b, now)));
            m.peak = m.peak.max(fast);
            m.lowest = m.lowest.min(tip.z);
            if fast < STIR || r.at - m.at >= DECIDE {
                let m = self.making.take()?;
                self.tired = true;
                return self.struck(m, tip, straight, hand, true);
            }
            if !m.told {
                let so_far = *m;
                let waited = r.at - m.at >= EARLY;
                let early = self
                    .struck(so_far, tip, straight, hand, false)
                    .filter(|s| waited || s.plain());
                if let Some(m) = self.making.as_mut() {
                    m.told = early.is_some();
                }
                return early;
            }
            return None;
        }
        if self.tired || fast < QUICK || now.lifted {
            return None;
        }
        // Back to where it began to stir, or to the top of the backlift.
        let been: Vec<_> = self.been.iter().copied().collect();
        let mut start = been.len() - 1;
        let mut peak = 0.0f32;
        while start > 0 {
            let s = speed(been[start - 1], been[start]);
            if s < STIR || been[start].lifted {
                break;
            }
            peak = peak.max(s);
            start -= 1;
        }
        let Point { at, tip: from, .. } = been[start];
        let lowest = been[start..]
            .iter()
            .map(|p| p.tip.z)
            .fold(f32::INFINITY, f32::min);
        self.making = Some(Making {
            from,
            at,
            peak,
            pace: 0.0,
            lowest,
            told: false,
        });
        None
    }

    /// What the swing `m` plays, with the top come to `tip`.
    fn struck(
        &self,
        m: Making,
        tip: Vec3,
        straight: Vec3,
        hand: Hand,
        settled: bool,
    ) -> Option<Struck> {
        if m.from.angle_between(tip) < LEAST {
            return None;
        }
        let chord = tip - m.from;
        let left_of = Vec3::Z.cross(straight);
        let (ahead, across) = (chord.dot(straight), chord.dot(left_of));
        // Told before it is through, an upright swing from behind has only
        // come back and down so far: it is on its way ahead.
        let ahead = if across.abs() < UPRIGHT * ahead.hypot(chord.z) {
            ahead.abs()
        } else {
            ahead
        };
        let left = if ahead.hypot(across) < 0.05 {
            0.0
        } else {
            across.atan2(ahead).to_degrees().clamp(-WIDEST, WIDEST)
        };
        let rising = tip.z - m.lowest >= RISE;
        let hard_to_leg = left * hand.side() > FLAT && m.peak >= HARD;
        let flat = across.abs() / chord.length().max(1e-3);
        // Rolled left as the blade hangs down, the face turns right. A level
        // bat's roll only tips it up or down.
        let been = self.been.iter().skip_while(|p| p.at < m.at);
        let roll: f32 = been
            .clone()
            .zip(been.skip(1))
            .map(|(a, b)| rolled(*a, *b))
            .sum();
        let turned = -roll.to_degrees() * hand.side();
        let meant = (turned.abs() - ROLLS).clamp(0.0, MOST_TURNED);
        let face = if flat < 0.5 {
            meant.copysign(turned).to_radians()
        } else {
            0.0
        };
        Some(Struck {
            swing: Swing {
                key: Key::Toward {
                    left: left.round() as i16,
                    long: rising || hard_to_leg,
                },
                at: m.at,
            },
            soft: m.peak < GENTLE,
            how: Manner {
                power: power(m.pace),
                face,
                flat: Some(flat),
            },
            too_hard: m.pace > TOO_HARD,
            settled,
        })
    }
}

/// How many balls the player taps along to, to find their lag.
pub const TAPS: usize = 5;

/// Whether a tap `late` seconds after the ball left the hand was meant for
/// it.
pub fn timely(late: f32) -> bool {
    (-0.25..=0.5).contains(&late)
}

/// How late the player acts on what they see, in seconds, from how late each
/// tap was: the average, the earliest and the latest left out. `None` until
/// there are enough.
pub fn lag(taps: &[f32]) -> Option<f32> {
    if taps.len() < TAPS {
        return None;
    }
    let mut taps = taps.to_vec();
    taps.sort_by(f32::total_cmp);
    let middle = &taps[1..taps.len() - 1];
    Some(middle.iter().sum::<f32>() / middle.len() as f32)
}

/// The phone's clock against the game's, from pings: the phone's time
/// less the page's, as told by the quickest of the last few round trips.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offset {
    /// Round trip and offset, newest last.
    pings: VecDeque<(f64, f64)>,
}

/// How many round trips are weighed.
const PINGS: usize = 8;

impl Offset {
    /// A ping `sent` from the page, answered by the phone at `phone`, back
    /// at the page at `back`.
    pub fn pong(&mut self, sent: f64, phone: f64, back: f64) {
        if back < sent {
            return;
        }
        self.pings
            .push_back((back - sent, phone - (sent + back) / 2.0));
        if self.pings.len() > PINGS {
            self.pings.pop_front();
        }
    }

    /// The page's time for the phone's `t`, once there has been a ping.
    pub fn page(&self, t: f64) -> Option<f64> {
        let (_, off) = self.pings.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(t - off)
    }

    /// How long the phone's word usually takes to come, in seconds.
    pub fn one_way(&self) -> Option<f64> {
        let mut trips: Vec<f64> = self.pings.iter().map(|p| p.0).collect();
        trips.sort_by(f64::total_cmp);
        trips.get(trips.len() / 2).map(|t| t / 2.0)
    }

    /// The quickest round trip, in seconds.
    pub fn round_trip(&self) -> Option<f64> {
        self.pings.iter().map(|p| p.0).min_by(f64::total_cmp)
    }
}

/// `text` as a QR code, drawn in SVG: dark squares on a light ground with
/// the quiet border round it that a camera needs.
pub fn qr_svg(text: &str) -> Option<String> {
    use qrcodegen::{QrCode, QrCodeEcc};
    let qr = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let (n, quiet) = (qr.size(), 4);
    let mut path = String::new();
    for y in 0..n {
        for x in 0..n {
            if qr.get_module(x, y) {
                path.push_str(&format!("M{},{}h1v1h-1z", x + quiet, y + quiet));
            }
        }
    }
    let all = n + 2 * quiet;
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {all} {all}\" \
         shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" \
         fill=\"#fff\"/><path d=\"{path}\" fill=\"#000\"/></svg>"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    /// The phone pointed level at the screen, turned slowly to `path[0]`
    /// and held still there half a second, then through `path` in `secs`,
    /// and still again at its end: the strokes, as (degrees left, long,
    /// soft, the frame each is timed at, from the start of the path).
    fn swung(path: &[(f32, f32)], secs: f64, hand: Hand) -> Vec<(i16, bool, bool, i64)> {
        let mut p = Phone::default();
        let mut t = 0.0;
        let mut out = Vec::new();
        let at = |p: &mut Phone, t: f64, (alpha, beta): (f32, f32)| {
            p.read(
                Reading {
                    at: t,
                    alpha,
                    beta,
                    gamma: 0.0,
                },
                hand,
            )
        };
        at(&mut p, t, (0.0, 0.0));
        assert!(p.aim());
        // Slowly round to where the swing starts, then still.
        for i in 1..=120 {
            t += FRAME;
            let k = i as f32 / 120.0;
            out.extend(at(&mut p, t, (path[0].0 * k, path[0].1 * k)));
        }
        for _ in 0..30 {
            t += FRAME;
            out.extend(at(&mut p, t, path[0]));
        }
        let start = t;
        let frames = (secs / FRAME).round() as usize;
        for i in 1..=frames {
            t += FRAME;
            let f = i as f32 / frames as f32 * (path.len() - 1) as f32;
            let (j, k) = (f.floor() as usize, f.fract());
            let (a, b) = (path[j], path[(j + 1).min(path.len() - 1)]);
            let lerp = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
            out.extend(at(&mut p, t, lerp));
        }
        for _ in 0..30 {
            t += FRAME;
            out.extend(at(&mut p, t, *path.last().unwrap()));
        }
        // Told of early, every swing is told of again.
        let mut early = None;
        for s in &out {
            match early.take() {
                Some(at) => assert!(s.settled && s.swing.at == at, "{out:?}"),
                None if !s.settled => early = Some(s.swing.at),
                None => {}
            }
        }
        assert_eq!(early, None);
        out.into_iter()
            .filter(|s| s.settled)
            .map(|s| {
                let Key::Toward { left, long } = s.swing.key else {
                    panic!("a phone swings the bat some way");
                };
                let level = left.abs() > 45;
                let flat = s.how.flat.expect("a phone says how flat");
                assert_eq!(flat > 0.5, level, "{left} {flat}");
                let frame = ((s.swing.at - start) / FRAME).round() as i64;
                (left, long, s.soft, frame)
            })
            .collect()
    }

    /// Up behind the head to down past the bowler's feet.
    const DRIVE: [(f32, f32); 2] = [(0.0, 120.0), (0.0, -40.0)];

    #[test]
    fn a_swing_through_the_line_drives_along_the_ground() {
        let s = swung(&DRIVE, 0.15, Hand::Right);
        assert_eq!(s.len(), 1, "{s:?}");
        let (left, long, soft, frame) = s[0];
        assert!(left.abs() <= 5, "{left}");
        assert!(!long && !soft);
        assert_eq!(frame, 0, "timed from when it began");
    }

    #[test]
    fn coming_up_through_the_ball_lofts_it() {
        let s = swung(
            &[(0.0, 120.0), (0.0, -30.0), (0.0, 30.0)],
            0.16,
            Hand::Right,
        );
        assert_eq!(s.len(), 1, "{s:?}");
        let (left, long, _, _) = s[0];
        assert!(left.abs() <= 5, "{left}");
        assert!(long, "lofted");
    }

    #[test]
    fn a_hard_flat_swing_to_leg_is_a_pull() {
        for hand in [Hand::Right, Hand::Left] {
            let side = hand.side();
            let path = [(-60.0 * side, 60.0), (90.0 * side, 0.0)];
            let s = swung(&path, 0.15, hand);
            assert_eq!(s.len(), 1, "{hand:?} {s:?}");
            let (left, long, soft, _) = s[0];
            assert!(f32::from(left) * side > 60.0, "{hand:?} {left}");
            assert!(long && !soft, "{hand:?}");
        }
    }

    #[test]
    fn a_pull_that_finishes_behind_square_stays_behind_square() {
        for hand in [Hand::Right, Hand::Left] {
            let side = hand.side();
            let path = [(-60.0 * side, 60.0), (130.0 * side, 0.0)];
            let s = swung(&path, 0.15, hand);
            assert_eq!(s.len(), 1, "{hand:?} {s:?}");
            let (left, long, _, _) = s[0];
            assert!(f32::from(left) * side > 90.0, "{hand:?} {left}");
            assert!(long, "{hand:?}");
        }
    }

    #[test]
    fn a_flat_swing_to_the_off_side_is_a_cut_along_the_ground() {
        let s = swung(&[(30.0, 70.0), (-90.0, -10.0)], 0.15, Hand::Right);
        assert_eq!(s.len(), 1, "{s:?}");
        let (left, long, _, _) = s[0];
        assert!(left < -60, "{left}");
        assert!(!long, "along the ground");
    }

    /// Backlifts, and swings down from the top of each: from level, over
    /// the top; from low toward the slips, up through the front; and from
    /// hanging at the feet, back the way it came, as a bat goes.
    const LIFTED: [[(f32, f32); 3]; 3] = [
        [(0.0, 0.0), (0.0, 120.0), (0.0, -40.0)],
        [(-25.0, -40.0), (0.0, 120.0), (0.0, -40.0)],
        [(0.0, -70.0), (0.0, -240.0), (0.0, -65.0)],
    ];

    #[test]
    fn a_quick_backlift_straight_into_a_swing_plays_only_the_swing() {
        for path in LIFTED {
            for lift in [0.2, 0.35] {
                let s = swung(&path, lift * 2.0, Hand::Right);
                assert_eq!(s.len(), 1, "{path:?} {lift} {s:?}");
                let (left, long, _, frame) = s[0];
                assert!(left.abs() <= 5, "{path:?} {lift} {left}");
                assert!(!long, "{path:?} {lift}");
                let top = (lift / FRAME).round() as i64;
                assert!((frame - top).abs() <= 1, "{path:?} {lift} {frame} {top}");
            }
        }
    }

    #[test]
    fn a_quick_backlift_alone_plays_nothing() {
        for path in LIFTED {
            let s = swung(&path[..2], 0.2, Hand::Right);
            assert_eq!(s, [], "{path:?}");
        }
    }

    #[test]
    fn a_flick_is_told_of_the_right_way_before_it_is_through() {
        for (path, way) in [
            (DRIVE, 0.0),
            ([(-60.0, 60.0), (90.0, 0.0)], 80.0),
            ([(30.0, 70.0), (-90.0, -10.0)], -80.0),
        ] {
            let mut p = Phone::default();
            let mut read = |at: f64, (alpha, beta): (f32, f32)| {
                let r = Reading {
                    at,
                    alpha,
                    beta,
                    gamma: 0.0,
                };
                let struck = p.read(r, Hand::Right);
                if at == 0.0 {
                    assert!(p.aim());
                }
                struck
            };
            read(0.0, (0.0, 0.0));
            let first = (0..90).find_map(|i| {
                let t = f64::from(i) * FRAME;
                let k = ((t - 0.5) / 0.2).clamp(0.0, 1.0) as f32;
                let [a, b] = path;
                let to = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
                read(1.0 + t, to).map(|s| (s, t - 0.5))
            });
            let (s, took) = first.expect("a swing");
            assert!(!s.settled && took < 0.12, "{path:?} {took}");
            let Key::Toward { left, .. } = s.swing.key else {
                panic!("a phone swings the bat some way");
            };
            assert!((f32::from(left) - way).abs() < 35.0, "{path:?} {left}");
        }
    }

    #[test]
    fn a_plain_flick_is_told_of_as_soon_as_it_has_turned() {
        let mut p = Phone::default();
        let read = |p: &mut Phone, at: f64, beta: f32| {
            p.read(
                Reading {
                    at,
                    alpha: 0.0,
                    beta,
                    gamma: 0.0,
                },
                Hand::Right,
            )
        };
        read(&mut p, 0.0, 0.0);
        assert!(p.aim());
        read(&mut p, FRAME, 120.0);
        for i in 1..40 {
            read(&mut p, FRAME + f64::from(i) * FRAME, 120.0);
        }
        let begins = 40.0 * FRAME;
        // Gathering speed and slowing, as a hand does, over 0.2 s.
        let told = (1..20).map(|i| f64::from(i) * FRAME).find(|t| {
            let u = (t / 0.2).min(1.0) as f32;
            let k = u * u * u * (10.0 + u * (6.0 * u - 15.0));
            read(&mut p, begins + t, 120.0 - 160.0 * k).is_some()
        });
        assert!(told.expect("a drive") < 0.085, "{told:?}");
    }

    #[test]
    fn a_slow_swing_plays_soft() {
        let s = swung(&DRIVE, 0.4, Hand::Right);
        assert_eq!(s.len(), 1, "{s:?}");
        assert!(s[0].2, "soft");
    }

    #[test]
    fn a_flick_has_full_power_and_a_wild_swing_is_too_hard() {
        // A drive in `secs`, one reading timed `late` seconds after it was.
        let drive = |secs: f64, late: f64| {
            let mut p = Phone::default();
            let mut out = None;
            let mut read = |p: &mut Phone, at: f64, beta: f32| {
                let r = Reading {
                    at,
                    alpha: 0.0,
                    beta,
                    gamma: 0.0,
                };
                out = out.or(p.read(r, Hand::Right).filter(|s| s.settled));
            };
            read(&mut p, 0.0, 0.0);
            assert!(p.aim());
            for i in 0..90 {
                let t = i as f64 * FRAME;
                let k = ((t - 0.5) / secs).clamp(0.0, 1.0) as f32;
                let late = if i == 34 { late } else { 0.0 };
                read(&mut p, 1.0 + t + late, 120.0 - 160.0 * k);
            }
            out.expect("a drive")
        };
        let [slow, flick, hard] = [0.36, 0.2, 0.12].map(|secs| drive(secs, 0.0));
        assert!((0.8..0.95).contains(&slow.how.power), "{slow:?}");
        assert!(flick.how.power == 1.0 && !flick.too_hard, "{flick:?}");
        assert!(hard.how.power > 1.0 && hard.too_hard, "{hard:?}");
        let jumped = drive(0.36, 0.012);
        let off = jumped.how.power - slow.how.power;
        assert!(off.abs() < 0.12 && !jumped.too_hard, "{jumped:?} {slow:?}");
    }

    #[test]
    fn rolling_the_wrist_turns_the_face_and_a_little_roll_does_not() {
        // The face of a drive rolled `gamma` degrees about the phone's
        // length, gripped `grip` degrees round.
        let face = |gamma: f32, grip: f32, hand: Hand| {
            let mut p = Phone::default();
            let mut out = None;
            for i in 0..60 {
                let k = ((i as f32 - 30.0) / 10.0).clamp(0.0, 1.0);
                let r = Reading {
                    at: f64::from(i) * FRAME,
                    alpha: 0.0,
                    beta: if i == 0 { 0.0 } else { 120.0 - 160.0 * k },
                    gamma: grip + gamma * k,
                };
                out = out.or(p.read(r, hand).filter(|s| s.settled));
                if i == 0 {
                    assert!(p.aim());
                }
            }
            out.expect("a drive").how.face.to_degrees()
        };
        for grip in [0.0, 60.0, -80.0] {
            assert_eq!(face(0.0, grip, Hand::Right), 0.0, "{grip}");
            assert_eq!(face(15.0, grip, Hand::Right), 0.0, "{grip}");
            // Hanging down, a turn left about the top is a turn right.
            assert!(face(40.0, grip, Hand::Right) < -10.0, "{grip}");
            assert!(face(-40.0, grip, Hand::Right) > 10.0, "{grip}");
            assert!(face(40.0, grip, Hand::Left) > 10.0, "{grip}");
        }
    }

    #[test]
    fn a_shake_or_a_slow_turn_plays_nothing() {
        assert_eq!(swung(&DRIVE, 1.5, Hand::Right), []);
        let shake: Vec<_> = (0..12)
            .map(|i| (0.0, 30.0 + 6.0 * (i % 2) as f32))
            .collect();
        assert_eq!(swung(&shake, 0.2, Hand::Right), []);
    }

    #[test]
    fn nothing_swings_until_the_phone_is_aimed() {
        let mut p = Phone::default();
        assert!(!p.aim());
        for i in 0..20 {
            let beta = 120.0 - 16.0 * i as f32;
            let r = Reading {
                at: i as f64 * FRAME,
                alpha: 0.0,
                beta,
                gamma: 0.0,
            };
            assert_eq!(p.read(r, Hand::Right), None);
        }
        assert_eq!(p.lift(0.3), None);
    }

    #[test]
    fn the_bat_is_up_as_far_as_the_phone() {
        let mut p = Phone::default();
        let mut read = |at, beta| {
            p.read(
                Reading {
                    at,
                    alpha: 0.0,
                    beta,
                    gamma: 0.0,
                },
                Hand::Right,
            );
        };
        read(0.0, 0.0);
        assert!(p.aim());
        assert_eq!(p.lift(1.0), None, "said nothing lately");
        let mut read = |at, beta| {
            p.read(
                Reading {
                    at,
                    alpha: 0.0,
                    beta,
                    gamma: 0.0,
                },
                Hand::Right,
            );
            p.lift(at).unwrap()
        };
        assert_eq!(read(1.0, -60.0), 0.0);
        assert!(read(2.0, 45.0) > 0.5);
        assert_eq!(read(3.0, 90.0), 1.0);
    }

    #[test]
    fn the_lag_is_the_average_tap_without_the_earliest_and_latest() {
        assert_eq!(lag(&[0.05; 4]), None);
        let found = lag(&[0.04, 0.45, 0.06, -0.2, 0.05]).unwrap();
        assert!((found - 0.05).abs() < 1e-6, "{found}");
    }

    #[test]
    fn a_link_is_drawn_as_a_qr_code() {
        let svg = qr_svg("https://andrewyao.app/cricket/bat.html#room=00ff").unwrap();
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
        assert!(svg.matches('M').count() > 100, "plenty of dark squares");
    }

    #[test]
    fn the_quickest_round_trip_sets_the_phone_clock() {
        let mut o = Offset::default();
        assert_eq!(o.page(5.0), None);
        // The phone runs 100 s ahead; the first trip waits on the way back.
        o.pong(10.0, 110.05, 10.5);
        o.pong(11.0, 111.02, 11.04);
        assert!((o.round_trip().unwrap() - 0.04).abs() < 1e-9);
        let page = o.page(120.0).unwrap();
        assert!((page - 20.0).abs() < 1e-9, "{page}");
    }
}
