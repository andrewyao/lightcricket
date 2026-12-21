//! Bat with a phone: held like the bat's handle, its top where the blade
//! would be. A quick swing of it plays a stroke there and then, the way the
//! top of the phone went, timed from when it began to move.

use std::collections::VecDeque;

use game::shot::Key;
use game::stance::Hand;
use glam::Vec3;

use crate::push::Swing;

/// What the phone said of itself at one moment: its orientation as the
/// browser's `deviceorientation` gives it, in degrees, and when, on the
/// game's clock.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Reading {
    pub at: f64,
    pub alpha: f32,
    pub beta: f32,
}

impl Reading {
    /// Which way the top of the phone points: x east, y north, z up. The
    /// turn about its own length (gamma) does not move the top.
    pub fn tip(self) -> Vec3 {
        let (a, b) = (self.alpha.to_radians(), self.beta.to_radians());
        Vec3::new(-a.sin() * b.cos(), a.cos() * b.cos(), b.sin())
    }
}

/// Turning slower than this, in radians a second, the phone is still.
const STIR: f32 = 1.5;
/// Turning faster, it is swung.
const QUICK: f32 = 5.0;
/// A swing never faster than this is a soft one.
const GENTLE: f32 = 8.0;
/// One at least this fast, flat to leg, is swung hard.
const HARD: f32 = 12.0;
/// The least a swing turns the phone, in radians, to count: a shake is not
/// a stroke.
const LEAST: f32 = 0.5;
/// How long a swing has to show its way, in seconds.
const DECIDE: f64 = 0.18;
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
/// The most a swing turns round from straight, in degrees.
const WIDEST: f32 = 105.0;

/// A stroke the phone swung.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Struck {
    pub swing: Swing,
    pub soft: bool,
}

/// A swing being made: where the top began, when, its fastest, and the
/// lowest the top has been.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Making {
    from: Vec3,
    at: f64,
    peak: f32,
    lowest: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phone {
    /// Level, toward the screen: where the phone was pointed when aimed.
    straight: Option<Vec3>,
    been: VecDeque<(f64, Vec3)>,
    making: Option<Making>,
    /// Whether a swing has just been played, and the phone not yet still.
    tired: bool,
    /// When the phone was last turning.
    stirred: f64,
}

/// Radians a second the top turned from `a` to `b`.
fn speed((ta, a): (f64, Vec3), (tb, b): (f64, Vec3)) -> f32 {
    let dt = (tb - ta) as f32;
    if dt <= 0.0 {
        return 0.0;
    }
    a.angle_between(b) / dt
}

impl Phone {
    /// Takes where the phone points now as straight at the screen. It must
    /// point somewhere level enough to tell.
    pub fn aim(&mut self) -> bool {
        let Some((_, tip)) = self.been.back() else {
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

    /// How far up the bat is held, 0 to 1, if the phone has said lately.
    pub fn lift(&self, now: f64) -> Option<f32> {
        let (at, tip) = self.been.back()?;
        (self.aimed() && now - at < STALE).then(|| ((tip.z + 0.3) / 1.2).clamp(0.0, 1.0))
    }

    /// Takes in `r`, and says what it swings, if it ends a swing, for a
    /// `hand`ed batter.
    pub fn read(&mut self, r: Reading, hand: Hand) -> Option<Struck> {
        let now = (r.at, r.tip());
        if self.been.back().is_some_and(|(t, _)| *t >= r.at) {
            return None;
        }
        let last = self.been.back().copied();
        self.been.push_back(now);
        while self.been.front().is_some_and(|(t, _)| *t < r.at - KEPT) {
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
            m.peak = m.peak.max(fast);
            m.lowest = m.lowest.min(now.1.z);
            if fast < STIR || r.at - m.at >= DECIDE {
                return self.end(now.1, straight, hand);
            }
            return None;
        }
        if self.tired || fast < QUICK {
            return None;
        }
        // Back to where it began to stir.
        let been: Vec<_> = self.been.iter().copied().collect();
        let mut start = been.len() - 1;
        let mut peak = 0.0f32;
        while start > 0 {
            let s = speed(been[start - 1], been[start]);
            if s < STIR {
                break;
            }
            peak = peak.max(s);
            start -= 1;
        }
        let (at, from) = been[start];
        let lowest = been[start..]
            .iter()
            .map(|(_, t)| t.z)
            .fold(f32::INFINITY, f32::min);
        self.making = Some(Making {
            from,
            at,
            peak,
            lowest,
        });
        None
    }

    /// Ends the swing being made, with the top at `tip`.
    fn end(&mut self, tip: Vec3, straight: Vec3, hand: Hand) -> Option<Struck> {
        let m = self.making.take()?;
        self.tired = true;
        if m.from.angle_between(tip) < LEAST {
            return None;
        }
        let chord = tip - m.from;
        let left_of = Vec3::Z.cross(straight);
        let (ahead, across) = (chord.dot(straight), chord.dot(left_of));
        let left = if ahead.hypot(across) < 0.05 {
            0.0
        } else {
            across.atan2(ahead).to_degrees().clamp(-WIDEST, WIDEST)
        };
        let rising = tip.z - m.lowest >= RISE;
        let hard_to_leg = left * hand.side() > FLAT && m.peak >= HARD;
        Some(Struck {
            swing: Swing {
                key: Key::Toward {
                    left: left.round() as i16,
                    long: rising || hard_to_leg,
                },
                at: m.at,
            },
            soft: m.peak < GENTLE,
        })
    }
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
    /// and held still there half a second, then through `path` in `secs`, and still again at its end:
    /// the strokes, as (degrees left, long, soft, the frame each is timed
    /// at, from the start of the path).
    fn swung(path: &[(f32, f32)], secs: f64, hand: Hand) -> Vec<(i16, bool, bool, i64)> {
        let mut p = Phone::default();
        let mut t = 0.0;
        let mut out = Vec::new();
        let at = |p: &mut Phone, t: f64, (alpha, beta): (f32, f32)| {
            p.read(Reading { at: t, alpha, beta }, hand)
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
        out.into_iter()
            .map(|s| {
                let Key::Toward { left, long } = s.swing.key else {
                    panic!("a phone swings the bat some way");
                };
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
    fn a_flat_swing_to_the_off_side_is_a_cut_along_the_ground() {
        let s = swung(&[(30.0, 70.0), (-90.0, -10.0)], 0.15, Hand::Right);
        assert_eq!(s.len(), 1, "{s:?}");
        let (left, long, _, _) = s[0];
        assert!(left < -60, "{left}");
        assert!(!long, "along the ground");
    }

    #[test]
    fn a_slow_swing_plays_soft() {
        let s = swung(&DRIVE, 0.4, Hand::Right);
        assert_eq!(s.len(), 1, "{s:?}");
        assert!(s[0].2, "soft");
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
