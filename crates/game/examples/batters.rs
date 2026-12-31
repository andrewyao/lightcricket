//! How often each kind of batter wins the chase, all the way through it, for
//! players who time it well and not so well: whether each is worth sending in.
//!
//! cargo run --release -p game --example batters -- [matches]

use game::batter::{Batter, Guard};
use game::difficulty::Difficulty;
use game::innings::{Format, Innings, Status};
use game::rand::{Rng, normal};
use game::shot::{Key, Manner, Shot, ideal};
use game::stance::{Hand, Stance};

/// The spread on the moment, seconds: of someone sharp, of a good club player,
/// and of someone new to it.
const JITTERS: [f32; 3] = [0.04, 0.07, 0.1];

/// The share of `matches` won, and the runs and wickets a hundred balls.
fn chases(batter: Batter, level: Difficulty, overs: u8, jitter: f32, matches: u64) -> [f32; 3] {
    let stance = Stance::new(Hand::Right);
    let format = Format {
        overs,
        running: true,
    };
    let (mut won, mut runs, mut outs, mut balls) = (0.0, 0.0, 0.0, 0.0);
    for seed in 0..matches {
        let mut rng = Rng::new(seed ^ 0x5eed);
        let mut i = Innings::of(format, level, Hand::Right, seed);
        for k in 0..i.order().len() {
            i.take_guard(
                k,
                Guard {
                    batter,
                    ..Guard::default()
                },
            );
        }
        while i.status() == Status::Batting {
            let d = i.bowl();
            let shot = ideal(&d.flight, &stance).map(|(at, stroke)| Shot {
                how: Manner::FULL,
                key: *Key::ALL
                    .iter()
                    .find(|k| k.strokes(Hand::Right).contains(&stroke))
                    .expect("a key plays it"),
                soft: false,
                pressed: at + normal(&mut rng) * jitter,
            });
            i.play_carefully(&d, stance, shot, (0.6, 0.4));
        }
        won += f32::from(u8::from(i.status() == Status::Won));
        runs += f32::from(i.runs);
        outs += f32::from(i.wickets);
        balls += f32::from(i.balls);
    }
    [won / matches as f32, runs / balls, outs / balls].map(|x| 100.0 * x)
}

fn main() {
    let matches = std::env::args().nth(1).and_then(|n| n.parse().ok());
    let matches = matches.unwrap_or(600);
    std::thread::scope(|s| {
        let rows: Vec<_> = Difficulty::ALL
            .into_iter()
            .flat_map(|level| Format::OVERS.map(|overs| (level, overs)))
            .flat_map(|(level, overs)| JITTERS.map(|j| (level, overs, j)))
            .map(|(level, overs, j)| {
                let row = move || Batter::ALL.map(|b| chases(b, level, overs, j, matches));
                (level, overs, j, s.spawn(row))
            })
            .collect();
        println!("won %, runs and wickets a hundred balls");
        for (level, overs, j, row) in rows {
            let row = row.join().expect("the chases end");
            let cells = Batter::ALL.iter().zip(row).map(|(b, [won, runs, outs])| {
                format!("{} {won:3.0}% {runs:4.0} {outs:4.1}", b.name())
            });
            let cells: Vec<_> = cells.collect();
            println!(
                "{:6} {overs:2} ±{j:.2}: {}",
                level.name(),
                cells.join(" | ")
            );
        }
    });
}
