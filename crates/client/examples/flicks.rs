//! How long a flick of the phone takes to be told of, for flicks that gather
//! speed and slow down as a hand's do: `cargo run -p client --example flicks`.
//! Or for real ones, saved by the game's "Record my swings": the same, with
//! `-- FILE`.

use client::phone::{Phone, Reading};
use game::shot::Key;
use game::stance::Hand;

/// A phone tells of itself this often, in seconds.
const FRAME: f64 = 1.0 / 60.0;

/// The way each flick goes, in degrees round and up.
const WAYS: [(&str, [(f32, f32); 3]); 7] = [
    ("drive", [(0.0, 120.0), (0.0, 40.0), (0.0, -40.0)]),
    ("short drive", [(0.0, 60.0), (0.0, 20.0), (0.0, -20.0)]),
    ("pull", [(-60.0, 60.0), (15.0, 30.0), (90.0, 0.0)]),
    ("cut", [(30.0, 70.0), (-30.0, 30.0), (-90.0, -10.0)]),
    ("short pull", [(-20.0, 20.0), (20.0, 10.0), (60.0, 0.0)]),
    // Down first, then round.
    ("curved pull", [(0.0, 70.0), (15.0, 5.0), (95.0, 0.0)]),
    ("curved cut", [(0.0, 70.0), (-15.0, 5.0), (-95.0, 0.0)]),
];

fn left(key: Key) -> i16 {
    key.left().unwrap_or(0)
}

/// Plays a recording back, and says what each thing asked for was taken to
/// be: how long after the swing began it was told of, and which way it went.
fn replay(file: &str) {
    let text = std::fs::read_to_string(file).expect("a recording to read");
    let number = |s: &str| s.parse::<f64>().expect("a number");
    let (mut hand, mut phone) = (Hand::Right, Phone::default());
    let mut asked: Vec<(f64, &str)> = Vec::new();
    let mut struck = Vec::new();
    let (mut last, mut gaps, mut waits) = (None, Vec::new(), Vec::new());
    for line in text.lines() {
        let words: Vec<_> = line.split(',').collect();
        match words[..] {
            ["hand", "left"] => hand = Hand::Left,
            ["straight", x, y, z] => {
                phone = Phone::aimed_at([x, y, z].map(|n| number(n) as f32).into());
            }
            ["asked", at, name] => asked.push((number(at), name)),
            ["read", at, came, a, b, c] => {
                let (at, came) = (number(at), number(came));
                gaps.extend(last.map(|l| at - l));
                waits.push(came - at);
                last = Some(at);
                let [alpha, beta, gamma] = [a, b, c].map(|n| number(n) as f32);
                let r = Reading {
                    at,
                    alpha,
                    beta,
                    gamma,
                };
                struck.extend(phone.read(r, hand).map(|s| (at, s)));
            }
            _ => {}
        }
    }
    let middle = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).map_or(0.0, |x| x * 1000.0)
    };
    println!(
        "{} readings, every {:.1} ms, {:.1} ms on the way",
        waits.len(),
        middle(&mut gaps),
        middle(&mut waits)
    );
    for (i, &(from, name)) in asked.iter().enumerate() {
        let to = asked.get(i + 1).map_or(f64::INFINITY, |a| a.0);
        print!("{name:15}");
        for (at, s) in struck.iter().filter(|(at, _)| (from..to).contains(at)) {
            let how = if s.settled { "settled" } else { "told" };
            let ms = (at - s.swing.at) * 1000.0;
            print!(" {how} {ms:.0} ms, {} left;", left(s.swing.key));
        }
        println!();
    }
}

fn main() {
    if let Some(file) = std::env::args().nth(1) {
        return replay(&file);
    }
    println!("flick         secs   told ms (least-most)   way first told, then settled");
    for (name, [a, by, b]) in WAYS {
        for secs in [0.12, 0.15, 0.2, 0.3] {
            let (mut told, mut ways) = (Vec::new(), Vec::new());
            // The flick begins anywhere between two readings.
            for phase in 0..8 {
                let begins = 1.0 + FRAME * f64::from(phase) / 8.0;
                let mut p = Phone::default();
                let mut struck = Vec::new();
                for i in 0..120 {
                    let at = f64::from(i) * FRAME;
                    let u = ((at - begins) / secs).clamp(0.0, 1.0) as f32;
                    // The least jerk that gets there: a hand's own path.
                    let k = u * u * u * (10.0 + u * (6.0 * u - 15.0));
                    let (alpha, beta) = if i == 0 {
                        (0.0, 0.0)
                    } else {
                        {
                            // A curve from `a` to `b`, through `by` at half way.
                            let bend = |a: f32, by: f32, b: f32| {
                                a + (b - a) * k + (by - (a + b) / 2.0) * 4.0 * k * (1.0 - k)
                            };
                            (bend(a.0, by.0, b.0), bend(a.1, by.1, b.1))
                        }
                    };
                    let r = Reading {
                        at,
                        alpha,
                        beta,
                        gamma: 0.0,
                    };
                    let s = p.read(r, Hand::Right);
                    if i == 0 {
                        assert!(p.aim());
                    } else if at >= begins {
                        struck.extend(s.map(|s| (at - begins, s)));
                    }
                }
                if let (Some(first), Some(last)) = (struck.first(), struck.last()) {
                    told.push(first.0 * 1000.0);
                    ways.push((left(first.1.swing.key), left(last.1.swing.key)));
                }
            }
            let least = told.iter().copied().fold(f64::INFINITY, f64::min);
            let most = told.iter().copied().fold(0.0, f64::max);
            println!(
                "{name:12} {secs:5.2}   {least:4.0}-{most:<4.0} ({} of 8)   {:?}",
                told.len(),
                ways.first()
            );
        }
    }
}
