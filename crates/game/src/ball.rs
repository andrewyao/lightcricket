//! A cricket ball's flight: gravity, air drag, swing through the air, and
//! its bounce, which differs on the hard pitch and the grass. Everything
//! steps at a fixed `DT`, so a flight is the same every time it is flown.

use glam::Vec3;

use crate::ground;

pub const RADIUS: f32 = 0.036;
pub const DT: f32 = 1.0 / 240.0;
const GRAVITY: f32 = 9.81;
/// Drag's deceleration over speed squared: ½ρ·Cd·A / m, with Cd 0.45 for
/// a 0.16 kg ball 72 mm across.
const DRAG: f32 = 0.0069;
/// Slower than this up or down at a bounce, the ball rolls instead.
const ROLL_BELOW: f32 = 0.7;
/// Slower than this along the ground, it has stopped.
const STOPPED: f32 = 0.08;

/// How a surface gives back a bounce.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Give {
    /// The share of the speed into the ground it rebounds with.
    restitution: f32,
    /// The share of the speed along the ground it keeps.
    grip: f32,
    /// Rolling's deceleration, m/s².
    roll: f32,
}

const PITCH_GIVE: Give = Give {
    restitution: 0.52,
    grip: 0.88,
    roll: 1.6,
};
const OUTFIELD_GIVE: Give = Give {
    restitution: 0.38,
    grip: 0.82,
    roll: 1.5,
};

fn give(p: Vec3) -> Give {
    if ground::on_pitch(p) {
        PITCH_GIVE
    } else {
        OUTFIELD_GIVE
    }
}

/// A ball in play.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Ball {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Sideways acceleration (+X) through the air before it first lands:
    /// swing for a quick bowler, drift for a spinner. m/s².
    pub drift: f32,
    /// Sideways speed (+X) it gains off the pitch at its first bounce:
    /// spin, or the seam. m/s.
    pub turn: f32,
    /// How many times it has bounced.
    pub bounces: u32,
    /// Rolling along the ground.
    pub rolling: bool,
}

impl Ball {
    /// A ball leaving `pos` at `vel`, with no movement of its own.
    pub fn new(pos: Vec3, vel: Vec3) -> Ball {
        Ball {
            pos,
            vel,
            drift: 0.0,
            turn: 0.0,
            bounces: 0,
            rolling: false,
        }
    }

    pub fn stopped(&self) -> bool {
        self.rolling && self.vel.length() < STOPPED
    }

    /// One step on. Returns where it bounced, if it did.
    pub fn step(&mut self) -> Option<Vec3> {
        if self.rolling {
            let speed = self.vel.length();
            let slow = give(self.pos).roll * DT + DRAG * speed * speed * DT;
            self.vel *= (speed - slow).max(0.0) / speed.max(1e-6);
            self.pos += self.vel * DT;
            return None;
        }
        let mut acc = Vec3::new(0.0, -GRAVITY, 0.0) - self.vel * (DRAG * self.vel.length());
        if self.bounces == 0 {
            acc.x += self.drift;
        }
        self.vel += acc * DT;
        self.pos += self.vel * DT;
        if self.pos.y >= RADIUS || self.vel.y >= 0.0 {
            return None;
        }
        // Back up to where it touched, then bounce.
        let over = (RADIUS - self.pos.y) / -self.vel.y;
        self.pos -= self.vel * over;
        let g = give(self.pos);
        let up = -self.vel.y * g.restitution;
        self.vel.x *= g.grip;
        self.vel.z *= g.grip;
        if self.bounces == 0 {
            self.vel.x += self.turn;
        }
        self.bounces += 1;
        let at = self.pos;
        if up < ROLL_BELOW {
            self.vel.y = 0.0;
            self.rolling = true;
        } else {
            self.vel.y = up;
            self.pos += self.vel * over;
        }
        self.pos.y = self.pos.y.max(RADIUS);
        Some(at)
    }
}

/// A flight, sampled every `DT` from `start`, in seconds since the ball
/// was bowled.
#[derive(Clone, Debug, PartialEq)]
pub struct Flight {
    pub start: f32,
    pub samples: Vec<Vec3>,
    /// When and where it bounced.
    pub bounces: Vec<(f32, Vec3)>,
}

impl Flight {
    /// Flies `ball` from `start` until `stop` says so, it stops, or `most`
    /// seconds pass. `stop` sees each new time and ball.
    pub fn fly(
        mut ball: Ball,
        start: f32,
        most: f32,
        mut stop: impl FnMut(f32, &Ball) -> bool,
    ) -> Flight {
        let mut flight = Flight {
            start,
            samples: vec![ball.pos],
            bounces: Vec::new(),
        };
        let steps = (most / DT).ceil() as usize;
        for i in 1..=steps {
            let t = start + i as f32 * DT;
            if let Some(at) = ball.step() {
                flight.bounces.push((t, at));
            }
            flight.samples.push(ball.pos);
            if ball.stopped() || stop(t, &ball) {
                break;
            }
        }
        flight
    }

    pub fn end(&self) -> f32 {
        self.time(self.samples.len() - 1)
    }

    /// The time of sample `i`.
    pub fn time(&self, i: usize) -> f32 {
        self.start + i as f32 * DT
    }

    /// Where the ball is at `t`, held at the ends.
    pub fn at(&self, t: f32) -> Vec3 {
        let f = ((t - self.start) / DT).max(0.0);
        let i = (f.floor() as usize).min(self.samples.len() - 1);
        let j = (i + 1).min(self.samples.len() - 1);
        self.samples[i].lerp(self.samples[j], f - i as f32)
    }

    /// Its velocity at `t`.
    pub fn vel(&self, t: f32) -> Vec3 {
        (self.at(t + DT / 2.0) - self.at(t - DT / 2.0)) / DT
    }

    /// The first time after `after` its centre comes to `z` from the
    /// higher side, if it does.
    pub fn crossing(&self, z: f32, after: f32) -> Option<f32> {
        let first = (((after - self.start) / DT).ceil().max(1.0)) as usize;
        (first..self.samples.len()).find_map(|i| {
            let (a, b) = (self.samples[i - 1].z, self.samples[i].z);
            (a > z && b <= z).then(|| self.time(i - 1) + DT * (a - z) / (a - b))
        })
    }

    /// The first bounce after `after`.
    pub fn first_bounce(&self, after: f32) -> Option<(f32, Vec3)> {
        self.bounces.iter().copied().find(|&(t, _)| t > after)
    }

    /// The flight up to `t`, then `rest` on from there.
    pub fn then(&self, t: f32, rest: Flight) -> Flight {
        let keep = (((t - self.start) / DT).floor() as usize + 1).min(self.samples.len());
        let mut samples = self.samples[..keep].to_vec();
        // Restart the clock on whole steps: the rest's samples follow on.
        let start = self.time(keep - 1);
        samples.extend(rest.samples.iter().skip(1));
        let mut bounces: Vec<_> = self
            .bounces
            .iter()
            .copied()
            .filter(|&(b, _)| b <= start)
            .collect();
        let shift = start - rest.start;
        bounces.extend(rest.bounces.iter().map(|&(b, p)| (b + shift, p)));
        Flight {
            start: self.start,
            samples,
            bounces,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_ball_rebounds_by_the_pitch_restitution() {
        let ball = Ball::new(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO);
        let flight = Flight::fly(ball, 0.0, 3.0, |_, _| false);
        let (t, _) = flight.bounces[0];
        let i = flight.bounces.len();
        assert!(i >= 2, "it bounces more than once");
        // Highest point between the first and second bounce.
        let second = flight.bounces[1].0;
        let top = (0..flight.samples.len())
            .filter(|&k| flight.time(k) > t && flight.time(k) < second)
            .map(|k| flight.samples[k].y)
            .fold(0.0, f32::max);
        let expect = (2.0 - RADIUS) * PITCH_GIVE.restitution.powi(2) + RADIUS;
        assert!(
            (top - expect).abs() < 0.05,
            "rebound {top}, expected about {expect}"
        );
    }

    #[test]
    fn grass_takes_more_out_of_a_bounce_than_the_pitch() {
        let drop = |x: f32| {
            let f = Flight::fly(
                Ball::new(Vec3::new(x, 2.0, 10.0), Vec3::ZERO),
                0.0,
                1.2,
                |_, _| false,
            );
            f.samples
                .iter()
                .skip_while(|p| p.y > RADIUS + 0.01)
                .map(|p| p.y)
                .fold(0.0, f32::max)
        };
        assert!(drop(0.0) > drop(20.0) * 1.3);
    }

    #[test]
    fn a_rolling_ball_slows_and_stops() {
        let mut ball = Ball::new(Vec3::new(20.0, RADIUS, 10.0), Vec3::new(10.0, 0.0, 0.0));
        ball.rolling = true;
        let flight = Flight::fly(ball, 0.0, 30.0, |_, _| false);
        let end = *flight.samples.last().unwrap();
        assert!(flight.end() < 10.0, "it stops in {}", flight.end());
        assert!(end.x > 40.0 && end.x < 55.0, "it rolls to {}", end.x);
    }

    #[test]
    fn drift_moves_the_ball_sideways_before_it_lands_and_turn_after() {
        let mut ball = Ball::new(Vec3::new(0.0, 2.0, 19.0), Vec3::new(0.0, -2.0, -35.0));
        let straight = Flight::fly(ball, 0.0, 0.6, |_, b| b.pos.z < 0.0);
        ball.drift = 2.0;
        let swung = Flight::fly(ball, 0.0, 0.6, |_, b| b.pos.z < 0.0);
        assert!(swung.samples.last().unwrap().x > straight.samples.last().unwrap().x + 0.1);
        ball.drift = 0.0;
        ball.turn = 1.0;
        let turned = Flight::fly(ball, 0.0, 0.6, |_, b| b.pos.z < 0.0);
        let (tb, _) = turned.bounces[0];
        assert!(
            turned.at(tb - 0.01).x.abs() < 1e-4,
            "no turn before it lands"
        );
        assert!(turned.samples.last().unwrap().x > 0.05, "it turns after");
    }

    #[test]
    fn a_flight_finds_when_it_crosses_a_plane() {
        let f = Flight::fly(
            Ball::new(Vec3::new(0.0, 3.0, 10.0), Vec3::new(0.0, 0.0, -20.0)),
            1.0,
            1.0,
            |_, _| false,
        );
        let t = f.crossing(0.0, 1.0).unwrap();
        // Half a second without the air; drag holds it back a little.
        assert!(t > 1.5 && t < 1.56, "crossed at {t}");
        assert!(f.at(t).z.abs() < 0.01);
    }
}
