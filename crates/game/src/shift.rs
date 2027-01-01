//! Fielders jogging across to a new field while the bowler waits.

use glam::Vec2;

use crate::fielding::{Fielder, Role, along, outside, part, place_name, ring_along, round};
use crate::stance::Hand;

/// How fast the one with the furthest to go jogs, in m/s, and how hard they set
/// off and pull up, in m/s².
pub const JOG: f32 = 6.5;
const SETS_OFF: f32 = 8.0;
const PULLS_UP: f32 = 4.0;
/// Seconds in a step.
const STEP: f32 = 1.0 / 60.0;

/// A field on its way to another: all of them go round the striker in the same
/// order, each the same share of their way at once, so that wherever they stop
/// they are as spread as the two fields are. Never more of them are outside the
/// ring than may be: one going out waits at it until another is in.
#[derive(Clone, Debug)]
pub struct Shift {
    now: [Fielder; 11],
    to: [Fielder; 11],
    /// The most who may be outside the ring.
    most: usize,
    /// How fast the one with the furthest to go is jogging.
    pace: f32,
}

/// How far it is from `a` to `b` round the striker, by the first of the way.
fn way(a: Vec2, b: Vec2) -> f32 {
    const FIRST: f32 = 0.02;
    part(a, b, FIRST).distance(a) / FIRST
}

impl Shift {
    /// `field`, already where it is meant to be.
    pub fn there(field: [Fielder; 11], most: usize) -> Shift {
        Shift {
            now: field,
            to: field,
            most,
            pace: 0.0,
        }
    }

    /// Sends them to `field`, keeping their order round the striker, each to the
    /// place that has them all run least. The keeper and the bowler are there at
    /// once.
    pub fn send(&mut self, field: [Fielder; 11]) {
        self.to = field;
        let moves = |f: &Fielder| !matches!(f.role, Role::Keeper | Role::Bowler);
        for (now, to) in self.now.iter_mut().zip(&field) {
            if !moves(to) {
                *now = *to;
            }
        }
        let in_order = |of: &[Fielder; 11]| {
            let mut who: Vec<usize> = (0..of.len()).filter(|&k| moves(&field[k])).collect();
            who.sort_by(|&a, &b| round(of[a].at).total_cmp(&round(of[b].at)));
            who
        };
        let (who, places) = (in_order(&self.now), in_order(&field));
        let n = who.len();
        let pairs = |by: usize| (0..n).map(move |k| (k, (k + by) % n));
        let cost = |by: usize| -> f32 {
            pairs(by)
                .map(|(k, p)| way(self.now[who[k]].at, field[places[p]].at).powi(2))
                .sum()
        };
        let best = (0..n).min_by(|&a, &b| cost(a).total_cmp(&cost(b)));
        for (k, p) in pairs(best.unwrap_or(0)) {
            self.to[who[k]] = field[places[p]];
        }
    }

    pub fn tick(&mut self, mut dt: f32) {
        while dt > 0.0 && !self.all_there() {
            self.step(dt.min(STEP));
            dt -= STEP;
        }
    }

    fn step(&mut self, dt: f32) {
        let mut out = self.now.iter().filter(|f| outside(f.at)).count();
        // The rest don't slow down for one who is waiting to go out.
        let full = out >= self.most;
        let waits =
            |f: &Fielder, to: &Fielder| full && !outside(f.at) && outside(part(f.at, to.at, 0.02));
        let most_far = (self.now.iter().zip(&self.to))
            .filter(|(f, to)| !waits(f, to))
            .map(|(f, to)| way(f.at, to.at))
            .fold(0.0, f32::max);
        self.pace = (self.pace + SETS_OFF * dt)
            .min(JOG)
            .min((2.0 * PULLS_UP * most_far).sqrt());
        let share = if most_far <= (self.pace * dt).max(0.01) {
            1.0
        } else {
            self.pace * dt / most_far
        };
        for (f, to) in self.now.iter_mut().zip(&self.to) {
            let far = way(f.at, to.at);
            let most = self.pace * dt;
            let share = if far > 0.01 {
                share.min(most / far)
            } else {
                1.0
            };
            let mut next = part(f.at, to.at, share);
            let by = f.at.distance(next);
            if by > most.max(0.01) {
                next = part(f.at, to.at, share * most / by);
            }
            match (outside(f.at), outside(next)) {
                (false, true) if out >= self.most => next = held(next),
                (false, true) => out += 1,
                (true, false) => out -= 1,
                _ => {}
            }
            f.going = (next - f.at) / dt;
            f.gone += f.at.distance(next);
            f.at = next;
        }
        if share >= 1.0 {
            self.pace = 0.0;
            for (f, to) in self.now.iter_mut().zip(&self.to) {
                if f.at == to.at {
                    f.going = Vec2::ZERO;
                }
            }
        }
    }

    pub fn all_there(&self) -> bool {
        (self.now.iter().zip(&self.to)).all(|(f, to)| f.at == to.at && f.going == Vec2::ZERO)
    }

    /// Has them all stop as far on their way as they can be in `secs`.
    pub fn settle(&mut self, secs: f32) {
        // They must have stopped, too.
        let secs = (secs - 2.0 * STEP).max(0.0);
        let there = |s: &Shift| {
            let mut then = s.clone();
            then.tick(secs);
            then.all_there()
        };
        if there(self) {
            return;
        }
        let (mut best, mut far) = (self.stopped(0.0), 1.0);
        let mut near = 0.0;
        for _ in 0..8 {
            let mid = 0.5 * (near + far);
            let then = self.stopped(mid);
            if there(&then) {
                (near, best) = (mid, then);
            } else {
                far = mid;
            }
        }
        *self = best;
    }

    /// This, but going only `share` of the way.
    fn stopped(&self, share: f32) -> Shift {
        let mut out = self.clone();
        let mut beyond = self.now.iter().filter(|f| outside(f.at)).count();
        for (f, to) in self.now.iter().zip(&mut out.to) {
            if f.at == to.at {
                continue;
            }
            to.at = part(f.at, to.at, share);
            to.role = Role::Field;
            if outside(f.at) && !outside(to.at) {
                beyond -= 1;
            }
        }
        for (f, to) in self.now.iter().zip(&mut out.to) {
            if !outside(f.at) && outside(to.at) {
                if beyond >= self.most {
                    to.at = held(to.at);
                } else {
                    beyond += 1;
                }
            }
        }
        if share == 0.0 {
            out.pace = 0.0;
            for f in &mut out.now {
                f.going = Vec2::ZERO;
            }
        }
        out
    }

    /// Everyone where they are going.
    pub fn arrive(&mut self) {
        for (f, to) in self.now.iter_mut().zip(&self.to) {
            f.at = to.at;
            f.going = Vec2::ZERO;
        }
        self.pace = 0.0;
    }

    /// The field as it stands, to a `hand`ed batter.
    pub fn field(&self, hand: Hand) -> [Fielder; 11] {
        let mut out = self.now;
        for (f, to) in out.iter_mut().zip(&self.to) {
            f.from = f.at;
            (f.role, f.name) = (to.role, to.name);
            if f.at != to.at && to.role == Role::Close {
                f.role = Role::Field;
            }
            if f.role == Role::Field {
                f.name = place_name(f.at * Vec2::new(hand.side(), 1.0));
            }
        }
        out
    }
}

/// `at`, outside the ring, brought back just inside it.
fn held(at: Vec2) -> Vec2 {
    let angle = round(at);
    along(angle, ring_along(angle) - 0.01)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::{ATTACK, Action};
    use crate::difficulty::Difficulty;
    use crate::innings::{Format, Innings};

    /// Every change of grip by every bowler, in the powerplay and after it.
    fn changes(mut see: impl FnMut(Innings, [Fielder; 11], [Fielder; 11])) {
        for style in &ATTACK {
            for hand in [Hand::Right, Hand::Left] {
                for balls in [0, 12] {
                    let (format, level) = (Format::default(), Difficulty::Medium);
                    let mut i = Innings::defending(format, level, hand, style, 4);
                    i.balls = balls;
                    for a in style.grips {
                        for b in style.grips.iter().filter(|b| b.name != a.name) {
                            let [a, b] = [a, b].map(|g| i.field_for(g, Action::default()));
                            see(i.clone(), a, b);
                        }
                    }
                }
            }
        }
    }

    fn out(field: &[Fielder; 11]) -> usize {
        field.iter().filter(|f| outside(f.at)).count()
    }

    #[test]
    fn with_time_everyone_gets_there_and_the_ring_is_kept_on_the_way() {
        changes(|i, a, b| {
            let mut s = Shift::there(a, i.most_out());
            s.send(b);
            for _ in 0..60 * 40 {
                let was = s.now;
                s.tick(STEP);
                assert!(out(&s.now) <= i.most_out());
                for (f, w) in s.now.iter().zip(&was) {
                    let far = f.at.distance(w.at);
                    assert!(far < JOG * STEP * 1.1 + 0.02, "a jump of {far}");
                }
            }
            assert!(s.all_there());
            for to in &b {
                let there = s.field(i.hand()).iter().any(|f| f.at == to.at);
                assert!(there, "no one at {}", to.name);
            }
        });
    }

    #[test]
    fn with_no_time_the_far_ones_stay_and_the_field_is_still_legal() {
        let (mut short, mut there) = (0, 0);
        changes(|i, a, b| {
            for waited in [0.0, 0.7, 3.0] {
                let mut s = Shift::there(a, i.most_out());
                s.send(b);
                s.tick(waited);
                s.settle(1.5);
                s.tick(1.5);
                assert!(s.all_there(), "no one is still jogging");
                let field = s.field(i.hand());
                assert!(out(&field) <= i.most_out());
                let sets = field.iter().filter(|f| f.role == Role::Field);
                let sets: Vec<Vec2> = sets.map(|f| f.at).collect();
                // But for one leaving the slips, or going in to them.
                let sets: Vec<Vec2> = sets.into_iter().filter(|p| p.length() > 20.0).collect();
                for (k, &a) in sets.iter().enumerate() {
                    for &b in &sets[k + 1..] {
                        let apart = crate::fielding::wrap(round(a) - round(b)).abs();
                        assert!(apart > 0.3, "{a} and {b}: {apart}");
                    }
                }
                for f in &field {
                    let home = b.iter().any(|to| to.at == f.at);
                    *if home { &mut there } else { &mut short } += 1;
                }
            }
        });
        assert!(short > 100 && there > 100, "{short} {there}");
    }
}
