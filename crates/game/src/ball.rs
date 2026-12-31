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
    drag: Drag,
    /// Rolling's deceleration, m/s².
    roll: f32,
}

/// What a bounce takes off the speed along the ground.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Drag {
    /// All but this share.
    Keeps(f32),
    /// This share of the blow into the ground: a ball that skims the grass
    /// hardly slows, one that drops steeply is held up.
    Rubs(f32),
}

impl Drag {
    /// The share of `along`, the speed along the ground, that is kept by a
    /// ball that came down at `down` and went up at `up`.
    fn keeps(self, along: f32, down: f32, up: f32) -> f32 {
        match self {
            Drag::Keeps(share) => share,
            Drag::Rubs(rub) => (1.0 - rub * (down + up) / along.max(1e-6)).max(0.4),
        }
    }
}

const PITCH_GIVE: Give = Give {
    restitution: 0.52,
    drag: Drag::Keeps(0.88),
    roll: 1.6,
};
const OUTFIELD_GIVE: Give = Give {
    restitution: 0.38,
    drag: Drag::Rubs(0.5),
    roll: 2.8,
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
    /// How high it comes up off its first bounce, against the usual.
    pub kick: f32,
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
            kick: 1.0,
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
            let was = self.pos;
            self.pos += self.vel * DT;
            return self.beyond(was);
        }
        let mut acc = Vec3::new(0.0, -GRAVITY, 0.0) - self.vel * (DRAG * self.vel.length());
        if self.bounces == 0 {
            acc.x += self.drift;
        }
        let was = self.pos;
        self.vel += acc * DT;
        self.pos += self.vel * DT;
        if let Some(at) = self.beyond(was) {
            return Some(at);
        }
        if self.pos.y >= RADIUS || self.vel.y >= 0.0 {
            return None;
        }
        // Back up to where it touched, then bounce.
        let over = (RADIUS - self.pos.y) / -self.vel.y;
        self.pos -= self.vel * over;
        let g = give(self.pos);
        let kick = if self.bounces == 0 { self.kick } else { 1.0 };
        let up = -self.vel.y * g.restitution * kick;
        let keeps = g.drag.keeps(self.vel.x.hypot(self.vel.z), -self.vel.y, up);
        self.vel.x *= keeps;
        self.vel.z *= keeps;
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

/// The share of its speed a ball comes back off a board, a wall or a sight
/// screen with.
const REBOUND: f32 = 0.35;
/// And the share it keeps among the seats, where it soon stops.
const AMONG_SEATS: f32 = 0.22;
/// Slower than this there, someone has it. m/s.
const PICKED_UP: f32 = 2.5;

impl Ball {
    /// Past the rope, coming from `was`: off the boards, the sight screens
    /// and the front of the stands, and down among the seats. Returns where
    /// it landed in them, if it did.
    fn beyond(&mut self, was: Vec3) -> Option<Vec3> {
        let out = ground::from_centre(self.pos);
        if out < ground::ROPE {
            return None;
        }
        let from = ground::from_centre(was);
        let y = self.pos.y;
        let crossed = |at: f32| (from < at) != (out < at);
        let wall = |at: f32, top: f32| crossed(at) && y < top;
        if wall(ground::BOARDS, ground::BOARD_HEIGHT)
            || wall(ground::STANDS, ground::PARAPET)
            || wall(ground::UPPER + 2.0, ground::UPPER_LIFT)
        {
            let away = Vec3::new(self.pos.x, 0.0, self.pos.z - ground::MID).normalize_or_zero();
            self.rebound(was, away);
            return None;
        }
        let end = |p: Vec3| (p.z - ground::MID).abs() < ground::SCREENS;
        if end(was) != end(self.pos)
            && self.pos.x.abs() < ground::SCREEN_SIZE.x / 2.0
            && y < ground::SCREEN_SIZE.y
        {
            self.rebound(was, Vec3::Z);
            return None;
        }
        let top = ground::seats(out, was.y)? + RADIUS;
        if y > top || self.stopped() {
            return None;
        }
        self.pos.y = top;
        self.vel *= AMONG_SEATS;
        self.vel.y = self.vel.y.abs();
        self.bounces += 1;
        if self.vel.length() < PICKED_UP {
            self.vel = Vec3::ZERO;
            self.rolling = true;
        }
        Some(self.pos)
    }

    /// Back to `was`, off something facing along `normal`.
    fn rebound(&mut self, was: Vec3, normal: Vec3) {
        self.pos = was;
        self.vel -= normal * self.vel.dot(normal) * (1.0 + REBOUND);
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
    fn a_ball_past_the_rope_never_stops_in_the_air() {
        let mut settled = 0;
        for way in 0..24 {
            let yaw = way as f32 * std::f32::consts::TAU / 24.0;
            for loft in [0.02_f32, 0.12, 0.3, 0.5, 0.7, 0.9] {
                for speed in [30.0, 36.0, 42.0] {
                    let dir = Vec3::new(yaw.sin() * loft.cos(), loft.sin(), yaw.cos() * loft.cos());
                    let mut ball = Ball::new(Vec3::new(0.0, 0.8, 1.9), dir * speed);
                    ball.bounces = 1;
                    let f = Flight::fly(ball, 0.0, 25.0, |_, _| false);
                    let end = *f.samples.last().unwrap();
                    let out = ground::from_centre(end);
                    let rests = end.y <= RADIUS + 1e-3
                        || ground::seats(out, end.y).is_some_and(|top| (end.y - top).abs() < 0.1);
                    assert!(rests, "{way} {loft} {speed}: hangs at {end}, {out} out");
                    assert!(f.samples.iter().all(|p| p.y > RADIUS - 1e-3));
                    settled += u32::from(end.y > 1.0);
                }
            }
        }
        assert!(settled > 20, "{settled} came down in the seats");
    }

    #[test]
    fn a_skimming_ball_hardly_slows_as_it_bounces() {
        let after = |vel: Vec3| {
            let mut ball = Ball::new(Vec3::new(20.0, 0.5, 10.0), vel);
            while ball.bounces == 0 {
                ball.step();
            }
            ball.vel.x
        };
        assert!(after(Vec3::new(30.0, -1.0, 0.0)) > 26.0);
        assert!(after(Vec3::new(15.0, -18.0, 0.0)) < 9.0);
    }

    #[test]
    fn a_rolling_ball_slows_and_stops() {
        let mut ball = Ball::new(Vec3::new(20.0, RADIUS, 10.0), Vec3::new(10.0, 0.0, 0.0));
        ball.rolling = true;
        let flight = Flight::fly(ball, 0.0, 30.0, |_, _| false);
        let end = *flight.samples.last().unwrap();
        assert!(flight.end() < 10.0, "it stops in {}", flight.end());
        assert!(end.x > 32.0 && end.x < 45.0, "it rolls to {}", end.x);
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
