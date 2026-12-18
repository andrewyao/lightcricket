//! Push at the ball: the mouse, or a finger held down, moves as the bat
//! does, and a quick flick swings it there and then. The way of the flick
//! is the way the ball goes, if it is met in time.

use std::collections::VecDeque;

use game::shot::Key;

/// The shortest flick that plays a stroke, in CSS pixels.
const LEAST: f32 = 30.0;
/// The longest that much of a flick may take, in seconds.
const QUICK: f64 = 0.12;
/// A flick further round from up than this, in radians, is a flick down. A
/// little below level still counts as sideways, for thumbs move in arcs.
const WIDEST: f32 = 1.9;

/// A flick this long is a long swing, in CSS pixels.
pub const LONG: f32 = 110.0;
/// A flick further round from up than this, in radians, goes sideways, and
/// its length matters.
const SIDEWAYS: f32 = 0.6;
/// How long a sideways flick has to show its length, in seconds.
const DECIDE: f64 = 0.09;

/// The bat swung.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Swing {
    pub key: Key,
    /// When the flick began to count, however long its length took to tell.
    pub at: f64,
}

/// Where the mouse or the finger has just been, in CSS pixels, y down, and
/// when it got to each place. The oldest is where it was `QUICK` ago.
#[derive(Clone, Debug, PartialEq)]
pub struct Push {
    been: VecDeque<(f64, [f32; 2])>,
    /// The sideways flick being made: where it began and when it counted.
    flick: Option<([f32; 2], f64)>,
}

/// How far `at` is from `from`, and which way: radians right of up.
fn way(from: [f32; 2], at: [f32; 2]) -> (f32, f32) {
    let (right, up) = (at[0] - from[0], from[1] - at[1]);
    (right.hypot(up), right.atan2(up))
}

impl Push {
    pub fn new(at: [f32; 2], now: f64) -> Push {
        Push {
            been: VecDeque::from([(now, at)]),
            flick: None,
        }
    }

    /// Where it is now.
    pub fn at(&self) -> [f32; 2] {
        self.been.back().map_or([0.0; 2], |(_, at)| *at)
    }

    /// Moves to `at`, and says how that swings, if it ends a flick. The
    /// next flick starts from there.
    pub fn moved(&mut self, at: [f32; 2], now: f64) -> Option<Swing> {
        self.been.push_back((now, at));
        // A place is left only when the next is reached.
        while self.been.get(1).is_some_and(|(t, _)| *t <= now - QUICK) {
            self.been.pop_front();
        }
        if self.flick.is_none() {
            let (from, round) = self
                .been
                .iter()
                .map(|(_, from)| (*from, way(*from, at)))
                .filter(|(_, (far, round))| *far >= LEAST && round.abs() <= WIDEST)
                .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .map(|(from, (_, round))| (from, round))?;
            self.flick = Some((from, now));
            if round.abs() <= SIDEWAYS {
                return self.swing();
            }
        }
        self.settle(now)
    }

    /// Ends a sideways flick once it is long, or has had its time.
    pub fn settle(&mut self, now: f64) -> Option<Swing> {
        let (from, since) = self.flick?;
        (way(from, self.at()).0 >= LONG || now - since >= DECIDE)
            .then(|| self.swing())
            .flatten()
    }

    /// Ends the flick being made, if one is, as long as it got.
    pub fn swing(&mut self) -> Option<Swing> {
        let (from, since) = self.flick?;
        let (far, round) = way(from, self.at());
        *self = Push::new(self.at(), since);
        Some(Swing {
            key: Key::Toward {
                left: -round.to_degrees().round() as i16,
                long: far >= LONG,
            },
            at: since,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    /// The swings from resting a second, then going through `path` (right
    /// and down from there), a step a frame, then resting again: degrees to
    /// the left, whether long, and the step each is timed at.
    fn swings(path: &[(f32, f32)]) -> Vec<(i16, bool, usize)> {
        let mut p = Push::new([200.0, 400.0], 0.0);
        let mut all = Vec::new();
        for i in 0..path.len() + 10 {
            let now = 1.0 + i as f64 * FRAME;
            all.extend(match path.get(i) {
                Some((x, y)) => p.moved([200.0 + x, 400.0 + y], now),
                None => p.settle(now),
            });
        }
        all.into_iter()
            .map(|s| {
                let Key::Toward { left, long } = s.key else {
                    panic!("a push swings the bat some way");
                };
                (left, long, ((s.at - 1.0) / FRAME).round() as usize)
            })
            .collect()
    }

    #[test]
    fn the_bat_goes_the_way_of_the_flick() {
        for (x, y, left) in [
            (0.0, -40.0, 0),
            (10.0, -40.0, -14),
            (-30.0, -30.0, 45),
            (30.0, -30.0, -45),
            (-40.0, 0.0, 90),
            (40.0, 5.0, -97),
        ] {
            let path = [(x / 2.0, y / 2.0), (x, y)];
            assert_eq!(swings(&path), [(left, false, 1)], "{x} {y}");
            // However few places the browser tells of.
            assert_eq!(swings(&path[1..]), [(left, false, 0)], "{x} {y}");
        }
    }

    #[test]
    fn a_sideways_flick_is_timed_from_its_start_however_long_it_gets() {
        for way in [-1.0, 1.0] {
            let path: Vec<_> = (1..=5).map(|i| (way * 35.0 * i as f32, 0.0)).collect();
            let left = -90 * way as i16;
            assert_eq!(swings(&path[..2]), [(left, false, 0)]);
            assert_eq!(swings(&path[..4]), [(left, true, 0)]);
        }
    }

    #[test]
    fn letting_go_ends_a_sideways_flick() {
        let mut p = Push::new([200.0, 400.0], 0.0);
        assert_eq!(p.moved([160.0, 400.0], 1.0), None);
        let key = Key::Toward {
            left: 90,
            long: false,
        };
        assert_eq!(p.swing(), Some(Swing { key, at: 1.0 }));
        assert_eq!(p.swing(), None);
    }

    #[test]
    fn a_short_a_slow_or_a_downward_move_plays_nothing() {
        let slow: Vec<_> = (1..100).map(|i| (0.0, -2.0 * i as f32)).collect();
        assert_eq!(swings(&[(0.0, -15.0), (0.0, -25.0)]), []);
        assert_eq!(swings(&[(0.0, 40.0), (20.0, 120.0)]), []);
        assert_eq!(swings(&slow), []);
    }

    #[test]
    fn drawing_back_first_does_not_spoil_the_flick() {
        let path = [(0.0, 30.0), (0.0, 60.0), (0.0, 40.0), (0.0, 20.0)];
        assert_eq!(swings(&path), [(0, false, 3)]);
    }

    #[test]
    fn a_second_flick_needs_the_whole_way_again() {
        let path = [(0.0, -35.0), (0.0, -50.0), (0.0, -70.0)];
        assert_eq!(swings(&path[..2]), [(0, false, 0)]);
        assert_eq!(swings(&path), [(0, false, 0), (0, false, 2)]);
    }
}
