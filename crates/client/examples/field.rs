//! Strips of frames of what the field does, headless, one PNG for each: a throw
//! from close by, the bowler's action, the keeper taking one, the umpire's
//! four, a run made safely, and a batter run out at each end.
//!
//! cargo run --release -p client --example field -- target/field [name]
//!
//! With a name, only the strips whose own starts with it.

use std::path::PathBuf;

use glam::Vec3;
use lightrender::{Offscreen, View, write_png};

use client::camera::{self, Angle, lens};
use client::frame::{Moment, ground, scene};
use client::nation::{Nation, Sides};
use client::people::{self, Look};
use client::swing::Backlift;
use game::difficulty::Difficulty;
use game::innings::Innings;
use game::play::{Outcome, Played};
use game::running::{Aim, End, Leg};
use game::shot::{self, Key, Manner, Shot};
use game::stance::{Hand, Stance};
use game::umpire::Dismissal;

const SIZE: [u32; 2] = [480, 320];
const ACROSS: usize = 4;

/// Many balls, each hit and run on with `calls` calls as soon as they can be.
fn balls(calls: usize) -> impl Iterator<Item = (Played, Shot)> {
    (0..4000u64).filter_map(move |seed| {
        let hand = [Hand::Right, Hand::Left][seed as usize / 2 % 2];
        let stance = Stance::new(hand);
        let mut innings = Innings::new(Difficulty::Medium, hand, seed);
        let d = innings.bowl();
        let (ideal, _) = shot::ideal(&d.flight, &stance)?;
        let shot = Shot {
            how: Manner::FULL,
            key: Key::ALL[seed as usize % 2],
            soft: false,
            pressed: ideal - 0.04 * (seed % 5) as f32,
        };
        let mut p = innings.play(&d, stance, Some(shot));
        let mut at = Vec::new();
        for _ in 0..calls {
            let next = p
                .legs
                .last()
                .map_or(p.bat? + 0.4, |l: &Leg| l.halfway() + 0.01);
            at.push(next);
            innings.call(&mut p, &at);
        }
        Some((p, shot))
    })
}

fn main() {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/field".into()),
    );
    let only = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&out).expect("the output directory can be made");
    let mut off = Offscreen::new(art::installed(), SIZE).expect("a GPU adapter");
    let aspect = off.aspect();
    let ground = ground();
    let sides = Sides {
        batting: Nation::Australia,
        fielding: Nation::WestIndies,
    };
    let mut strip = |name: &str,
                     (p, shot): &(Played, Shot),
                     from: f32,
                     step: f32,
                     count: usize,
                     view: &dyn Fn(f32) -> View| {
        if !name.starts_with(&only) {
            return;
        }
        let [w, h] = SIZE.map(|n| n as usize);
        let rows = count.div_ceil(ACROSS);
        let mut sheet = vec![0u8; w * ACROSS * h * rows * 4];
        for k in 0..count {
            let t = from + step * k as f32;
            let m = Moment {
                delivery: &p.delivery,
                played: Some(p),
                stance: p.stance,
                shot: p.stroked.map(|s| (*shot, s.stroke)),
                backlift: Backlift::Timed,
                told: None,
                t,
                first_person: false,
                sides,
                batters: Look::OPENERS,
                still: false,
            };
            let rgba = off.render(&view(t), &scene(&ground, &m, 1.0).draw());
            for y in 0..h {
                let to = ((k / ACROSS * h + y) * w * ACROSS + k % ACROSS * w) * 4;
                sheet[to..to + w * 4].copy_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]);
            }
        }
        let size = [w * ACROSS, h * rows].map(|n| n as u32);
        write_png(&out.join(format!("{name}.png")), size, &sheet).expect("the PNG writes");
        println!(
            "{name}: {:?}, thrown {:?}, legs {:?}",
            p.outcome, p.throw, p.legs
        );
    };

    let aimed = |p: &Played, end| p.throw.is_some_and(|t| t.end == end && t.aim != Aim::Wild);
    let thrown = |p: &Played| {
        let c = p.chase.expect("someone fielded it");
        p.throw.is_some() && c.by > 1 && p.path.at(c.arrive).y < 0.3
    };
    for (n, ball) in balls(0)
        .filter(|(p, _)| p.throw.is_some() && thrown(p))
        .take(2)
        .enumerate()
    {
        let throw = ball.0.throw.expect("it was thrown");
        let way = (throw.to() - throw.from).with_y(0.0).normalize();
        for (side, eye) in [("side", way.cross(Vec3::Y)), ("front", way)] {
            let at = throw.from.with_y(1.1);
            let view = lens(at + eye * 5.5 + Vec3::Y * 0.4, at, aspect, 36.0);
            let name = format!("throw-{n}-{side}");
            strip(&name, &ball, throw.released - 0.65, 0.09, 12, &|_| view);
        }
    }

    let ball = balls(0).next().expect("a ball is bowled");
    let at = people::bowler(&ball.0.delivery, 0.0).feet.with_y(1.15);
    for (side, eye) in [("side", Vec3::X), ("front", Vec3::NEG_Z)] {
        let view = lens(at + eye * 7.0, at, aspect, 36.0);
        strip(&format!("bowl-{side}"), &ball, -0.5, 0.075, 12, &|_| view);
    }

    let left = balls(0).find(|(p, _)| p.bat.is_none() && p.outcome == Outcome::Dot);
    if let Some(ball) = left {
        let keeper = ball.0.delivery.field[0].at;
        let at = Vec3::new(keeper.x, 0.9, keeper.y);
        for (side, eye) in [("side", Vec3::X), ("front", Vec3::Z)] {
            let view = lens(at + eye * 7.0, at, aspect, 36.0);
            strip(&format!("keeper-{side}"), &ball, 0.0, 0.12, 12, &|_| view);
        }
    }

    let four = balls(0).find(|(p, _)| p.outcome == Outcome::Four);
    let ball = four.expect("a four");
    let dead = ball.0.dead;
    strip("four", &ball, dead + people::DECIDES, 0.18, 12, &|t| {
        camera::umpire(&ball.0, t, aspect).unwrap_or_else(|| camera::behind(aspect))
    });

    let at = people::umpire_at(&ball.0.delivery).with_y(1.25);
    let near = lens(at + Vec3::new(-0.5, 0.2, -3.2), at, aspect, 30.0);
    strip(
        "four-near",
        &ball,
        dead + people::DECIDES + 0.3,
        0.1,
        12,
        &|_| near,
    );

    // Taken on the run, from the side and from where the ball comes from.
    let ran = |p: &Played| p.chase.is_some_and(|c| c.from.distance(c.to) > 5.0);
    let caught = |p: &Played| matches!(p.outcome, Outcome::Out(Dismissal::Caught { .. }));
    for (name, is_caught) in [("catch", true), ("stop", false)] {
        let some = balls(0).filter(|(p, _)| {
            ran(p) && caught(p) == is_caught && matches!(p.outcome, Outcome::Out(_) | Outcome::Dot)
        });
        for (n, ball) in some.take(3).enumerate() {
            let c = ball.0.chase.expect("chased");
            let back = (ball.0.path.at(c.arrive - 0.2) - ball.0.path.at(c.arrive))
                .with_y(0.0)
                .normalize_or(Vec3::NEG_Z);
            let at = c.to.with_y(1.1);
            let eye = at + back * 7.0 + back.cross(Vec3::Y) * 4.0 + Vec3::Y * 0.8;
            let view = lens(eye, at, aspect, 36.0);
            strip(
                &format!("{name}-{n}"),
                &ball,
                c.arrive - 0.7,
                0.1,
                12,
                &|_| view,
            );
        }
    }

    for end in [End::Striker, End::Bowler] {
        let throw_in = |p: &Played, t: f32| {
            let ball = people::held(p, t).unwrap_or_else(|| p.path.at(t));
            camera::replay(Angle::ThrowIn, p, t, ball, false, aspect)
        };
        let safe = |p: &Played| {
            p.outcome == Outcome::Runs(1)
                && aimed(p, end)
                && p.throw
                    .is_some_and(|t| t.aim == Aim::Direct && t.arrives > p.legs[0].end + 0.6)
        };
        let out = |p: &Played| {
            let close = |t: game::running::Throw| {
                p.legs
                    .last()
                    .is_some_and(|l| (0.0..0.6).contains(&(l.end - t.done())))
            };
            matches!(p.outcome, Outcome::Out(Dismissal::RunOut { .. }))
                && p.throw.is_some_and(close)
        };
        if let Some(ball) = balls(1).find(|(p, _)| safe(p)) {
            let from = ball.0.throw.expect("thrown").arrives - 0.3;
            strip(&format!("safe-{end:?}"), &ball, from, 0.1, 8, &|t| {
                throw_in(&ball.0, t)
            });
        }
        let ran = (1..4).find_map(|n| balls(n).find(|(p, _)| aimed(p, end) && out(p)));
        if let Some(ball) = ran {
            let from = ball.0.throw.expect("thrown").done() - 0.25;
            strip(&format!("runout-{end:?}"), &ball, from, 0.05, 12, &|t| {
                throw_in(&ball.0, t)
            });
        }
    }
}
