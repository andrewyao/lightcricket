//! Fielders jogging across to a new field while the bowler waits.

use glam::Vec2;

use crate::fielding::{Fielder, Role, outside, place_name};
use crate::stance::Hand;

/// How fast they jog, in m/s, and how hard they set off and pull up, in m/s².
pub const JOG: f32 = 5.0;
const SETS_OFF: f32 = 8.0;
const PULLS_UP: f32 = 4.0;
/// Seconds in a step.
const STEP: f32 = 1.0 / 60.0;

/// A field on its way to another. Never more of them are outside the ring than
/// may be: one going out waits at it until another is in.
#[derive(Clone, Debug)]
pub struct Shift {
    now: [Fielder; 11],
    to: [Fielder; 11],
    /// The most who may be outside the ring.
    most: usize,
}

impl Shift {
    /// `field`, already where it is meant to be.
    pub fn there(field: [Fielder; 11], most: usize) -> Shift {
        Shift {
            now: field,
            to: field,
            most,
        }
    }

    /// Sends them to `field`, each to the place that has them all run least.
    /// The keeper and the bowler are there at once.
    pub fn send(&mut self, field: [Fielder; 11]) {
        self.to = field;
        for (now, to) in self.now.iter_mut().zip(&field) {
            if matches!(to.role, Role::Keeper | Role::Bowler) {
                *now = *to;
            }
        }
        let far = |a: &Fielder, b: &Fielder| a.at.distance_squared(b.at);
        let mut swapped = true;
        while swapped {
            swapped = false;
            for a in 1..10 {
                for b in a + 1..10 {
                    let [now, to] = [&self.now, &self.to];
                    let kept = far(&now[a], &to[a]) + far(&now[b], &to[b]);
                    let crossed = far(&now[a], &to[b]) + far(&now[b], &to[a]);
                    if crossed < kept - 0.01 {
                        self.to.swap(a, b);
                        swapped = true;
                    }
                }
            }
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
        for (f, to) in self.now.iter_mut().zip(&self.to) {
            let way = to.at - f.at;
            let far = way.length();
            if far == 0.0 {
                f.going = Vec2::ZERO;
                continue;
            }
            let pace = JOG.min((2.0 * PULLS_UP * far).sqrt());
            let wants = way / far * pace;
            f.going += (wants - f.going).clamp_length_max(SETS_OFF * dt);
            let by = f.going * dt;
            let next = if far <= by.length().max(0.01) {
                to.at
            } else {
                f.at + by
            };
            match (outside(f.at), outside(next)) {
                (false, true) if out >= self.most => {
                    f.going = Vec2::ZERO;
                    continue;
                }
                (false, true) => out += 1,
                (true, false) => out -= 1,
                _ => {}
            }
            f.gone += f.at.distance(next);
            f.at = next;
        }
    }

    pub fn all_there(&self) -> bool {
        (self.now.iter().zip(&self.to)).all(|(f, to)| f.at == to.at && f.going == Vec2::ZERO)
    }

    /// Has only those who can be there in `secs` go on. The rest pull up where
    /// they are.
    pub fn settle(&mut self, secs: f32) {
        let mut stopping = [false; 11];
        // They must have stopped, too.
        let secs = (secs - 2.0 * STEP).max(0.0);
        loop {
            let mut then = self.clone();
            then.tick(secs);
            let mut all = true;
            for (k, stops) in stopping.iter_mut().enumerate() {
                let f = &mut self.now[k];
                if then.now[k].at == self.to[k].at {
                    continue;
                }
                all = false;
                if *stops {
                    // No room to pull up in.
                    f.going = Vec2::ZERO;
                }
                self.to[k].at = f.at + f.going * f.going.length() / (2.0 * PULLS_UP);
                self.to[k].role = Role::Field;
                *stops = true;
            }
            if all {
                return;
            }
        }
    }

    /// Everyone where they are going.
    pub fn arrive(&mut self) {
        for (f, to) in self.now.iter_mut().zip(&self.to) {
            f.at = to.at;
            f.going = Vec2::ZERO;
        }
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
                    assert!(f.at.distance(w.at) < JOG * STEP + 0.02, "a jump");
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
                for f in &field {
                    let home = b.iter().any(|to| to.at == f.at);
                    *if home { &mut there } else { &mut short } += 1;
                }
            }
        });
        assert!(short > 100 && there > 100, "{short} {there}");
    }
}
