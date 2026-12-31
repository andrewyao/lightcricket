//! How the game plays out over many balls: what the strokes score, how
//! often the ball goes in the air, where the edges go and who catches
//! them. A batter who picks the right key and presses near the moment,
//! `JITTER` seconds either way.
//!
//! cargo run --release -p game --example tally -- [balls] [easy|medium|hard]
//!
//! With TALLY_PUSH set they swing the stroke's own way instead, 10 degrees
//! either side. With TALLY_HUMAN set they press no sooner than `REACTION`
//! after the ball is bowled, however soon the moment comes. With
//! TALLY_POWER they swing that share of full speed, as a phone can.

use std::collections::BTreeMap;

use game::delivery::Bowler;
use game::difficulty::Difficulty;
use game::innings::{Format, Innings};
use game::play::Outcome;
use game::rand::{Rng, normal};
use game::shot::{Contact, Key, Manner, Shot, Stroke, ideal, ideal_on, late_window};
use game::stance::{Hand, Stance};
use game::umpire::Dismissal;

/// A good club batter's spread on the moment, seconds.
const JITTER: f32 = 0.07;
/// The soonest a person who waits to see the ball can press, seconds.
const REACTION: f32 = 0.3;
/// Off the bat, landing farther than this is in the air.
const AERIAL: f32 = 12.0;

/// Closer to straight than this, in radians, a hit is on neither side.
const STRAIGHT: f32 = 0.2;

/// How soon a batter calls a run after the hit, and what they leave to spare
/// of the throw: as a person would, not always right.
fn calling(rng: &mut Rng) -> (f32, f32) {
    let react = (0.6 + normal(rng) * 0.15).max(0.3);
    (react, 0.4 + normal(rng) * 0.35)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let balls: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(3000);
    let difficulty = match args.next().as_deref() {
        Some("easy") => Difficulty::Easy,
        Some("hard") => Difficulty::Hard,
        _ => Difficulty::Medium,
    };
    let jitter: f32 = args.next().and_then(|n| n.parse().ok()).unwrap_or(JITTER);
    let soonest = if std::env::var_os("TALLY_HUMAN").is_some() {
        REACTION
    } else {
        f32::NEG_INFINITY
    };
    let power: f32 = std::env::var("TALLY_POWER")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1.0);
    let manner = Manner {
        power,
        ..Manner::FULL
    };
    let format = Format {
        overs: std::env::var("TALLY_OVERS")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(10),
        running: std::env::var_os("TALLY_NO_RUNNING").is_none(),
    };
    let mut bowlers: BTreeMap<&str, (u32, u32, u32)> = BTreeMap::new();
    let mut how: BTreeMap<String, u32> = BTreeMap::new();
    let hand = Hand::Right;
    let stance = Stance::new(hand);
    let mut rng = Rng::new(99);
    let mut outcomes: BTreeMap<String, u32> = BTreeMap::new();
    let mut strokes: BTreeMap<String, u32> = BTreeMap::new();
    let (mut middled, mut aerial, mut edges, mut slipward, mut runs) = (0, 0, 0, 0, 0u32);
    let mut inn = Innings::new(difficulty, hand, 7);
    let mut by_stroke: BTreeMap<String, (u32, f32, f32, f32, f32)> = BTreeMap::new();
    let mut catches: BTreeMap<String, u32> = BTreeMap::new();
    // Sixes off a press on the line (the sure six), and the rest.
    let mut sixes = [0u32; 2];
    // Presses, those past the sweet time, and those past the slider's band.
    let (mut presses, mut late, mut too_late) = (0u32, 0u32, 0u32);
    for n in 0..balls {
        if n % 60 == 0 {
            inn = Innings::new(difficulty, hand, n as u64);
        }
        let d = inn.bowl();
        let shot = ideal(&d.flight, &stance).map(|(at, stroke)| Shot {
            how: manner,
            key: if std::env::var_os("TALLY_PUSH").is_some() {
                let way = stroke.spec().yaw.to_degrees() + normal(&mut rng) * 10.0;
                Key::Toward {
                    left: way as i16,
                    long: true,
                }
            } else {
                *Key::ALL
                    .iter()
                    .find(|k| k.strokes(hand).contains(&stroke))
                    .expect("every stroke has a key")
            },
            soft: false,
            pressed: (at + normal(&mut rng) * jitter).max(soonest),
        });
        if let (Some(shot), Some((at, stroke))) = (shot, ideal(&d.flight, &stance)) {
            let off = shot.pressed - at;
            let tolerance = difficulty.tolerance();
            presses += 1;
            late += u32::from(off > tolerance.sweet);
            too_late += u32::from(off > late_window(&d.flight, &stance, stroke, tolerance.window));
        }
        let calls = calling(&mut rng);
        let p = inn.play_carefully(&d, stance, shot, calls);
        if p.outcome == Outcome::Six {
            sixes[usize::from(!p.stroked.is_some_and(|s| s.perfect))] += 1;
        }
        runs += u32::from(p.outcome.runs());
        let b = bowlers.entry(d.style.name).or_default();
        b.0 += 1;
        b.1 += u32::from(p.outcome.runs());
        b.2 += u32::from(matches!(p.outcome, Outcome::Out(_)));
        if let Outcome::Out(o) = p.outcome {
            let stroke = p.stroked.map_or("left".to_owned(), |s| {
                let contact = match s.hit.map(|h| h.contact) {
                    None => "beaten",
                    Some(Contact::Middled { .. }) => "middled",
                    Some(Contact::Edged { .. }) => "edged",
                };
                format!("{:?} {contact}", s.stroke)
            });
            let o = match o {
                Dismissal::Caught { by } => format!("caught {}", d.field[by].name),
                o => format!("{o:?}"),
            };
            *how.entry(format!("{:14} {o:22} {stroke}", d.style.name))
                .or_default() += 1;
        }
        let name = match p.outcome {
            Outcome::Out(Dismissal::Caught { by }) => {
                format!("caught {}", d.field[by].name)
            }
            o => format!("{o:?}"),
        };
        *outcomes.entry(name).or_default() += 1;
        let Some(s) = p.stroked else { continue };
        let Some(hit) = s.hit else { continue };
        *strokes.entry(format!("{:?}", s.stroke)).or_default() += 1;
        let row = by_stroke
            .entry(format!(
                "{:?} {}",
                s.stroke,
                match hit.contact {
                    Contact::Middled { .. } => "mid",
                    _ => "edge",
                }
            ))
            .or_default();
        row.0 += 1;
        row.1 += f32::from(p.outcome.runs() as u8);
        row.2 += hit.vel.length();
        row.3 += p.path.first_bounce(hit.at).map_or(99.0, |(_, at)| {
            glam::Vec2::new(at.x - hit.point.x, at.z - hit.point.z).length()
        });
        if matches!(p.outcome, Outcome::Out(_)) {
            row.4 += 1.0;
        }
        if let Outcome::Out(Dismissal::Caught { by }) = p.outcome {
            *catches
                .entry(format!(
                    "{:?} {} {}",
                    s.stroke,
                    match hit.contact {
                        Contact::Middled { .. } => "mid",
                        Contact::Edged { outside: true } => "outside",
                        _ => "inside",
                    },
                    d.field[by].name
                ))
                .or_default() += 1;
        }
        match hit.contact {
            Contact::Middled { .. } => {
                middled += 1;
                let landed = p.path.first_bounce(hit.at).map(|(_, at)| at);
                let gone = landed.map_or(f32::INFINITY, |at| {
                    glam::Vec2::new(at.x - hit.point.x, at.z - hit.point.z).length()
                });
                if gone > AERIAL {
                    aerial += 1;
                }
            }
            Contact::Edged { .. } => {
                edges += 1;
                // Behind square on the off side: toward the keeper and slips.
                if hit.vel.z < 0.0 && hit.vel.x * hand.side() < 0.0 {
                    slipward += 1;
                }
            }
        }
    }
    println!(
        "{balls} balls, {difficulty:?}: {runs} runs, {:.2} an over",
        runs as f32 * 6.0 / balls as f32
    );
    let pc = |n: u32, of: u32| 100.0 * n as f32 / of.max(1) as f32;
    println!(
        "late: {:.1}% past the sweet time, {:.1}% past the band",
        pc(late, presses),
        pc(too_late, presses)
    );
    let mut v: Vec<_> = outcomes.into_iter().collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.1));
    for (k, c) in v {
        println!("  {c:5}  {:5.1}%  {k}", pc(c, balls as u32));
    }
    println!(
        "middled {middled}: {:.0}% in the air past {AERIAL} m; edged {edges}: {:.0}% toward the slips",
        pc(aerial, middled),
        pc(slipward, edges)
    );
    for (k, (n, r, v, l, o)) in &by_stroke {
        let n_ = *n as f32;
        println!(
            "  {k:22} {n:5}  {:.2} runs  {:4.1} m/s  lands {:5.1} m  out {:.0}%",
            r / n_,
            v / n_,
            l / n_,
            100.0 * o / n_
        );
    }
    let mut c: Vec<_> = catches.into_iter().collect();
    c.sort_by_key(|e| std::cmp::Reverse(e.1));
    for (k, n) in c.iter().take(12) {
        println!("  caught: {n:4} {k}");
    }
    for (name, (balls, runs, outs)) in &bowlers {
        println!(
            "  {name:14} {:.2} an over, a wicket every {:.0} balls",
            *runs as f32 * 6.0 / *balls as f32,
            *balls as f32 / (*outs).max(1) as f32
        );
    }
    if std::env::var_os("TALLY_OUTS").is_some() {
        let mut h: Vec<_> = how.into_iter().collect();
        h.sort_by_key(|e| std::cmp::Reverse(e.1));
        for (k, n) in h.iter().take(25) {
            println!("  out {n:4} {k}");
        }
    }
    // Whole chases: how often this batter gets there.
    let chases = 400;
    println!("sixes: {} on the line, {} otherwise", sixes[0], sixes[1]);
    let mut won = 0;
    let mut scores = Vec::new();
    for seed in 0..chases {
        let mut inn = Innings::of(format, difficulty, hand, 10_000 + seed);
        let target = inn.target.expect("a chase has a target");
        // Batting on regardless, to see the whole innings.
        inn.target = None;
        while inn.status() == game::innings::Status::Batting {
            let d = inn.bowl();
            let shot = ideal(&d.flight, &stance).map(|(at, stroke)| Shot {
                how: manner,
                key: *Key::ALL
                    .iter()
                    .find(|k| k.strokes(hand).contains(&stroke))
                    .expect("every stroke has a key"),
                soft: false,
                pressed: (at + normal(&mut rng) * jitter).max(soonest),
            });
            {
                let calls = calling(&mut rng);
                inn.play_carefully(&d, stance, shot, calls);
            }
        }
        won += u32::from(inn.runs >= target);
        scores.push(inn.runs);
    }
    scores.sort_unstable();
    println!(
        "{} overs{}, chasing {}: won {:.0}%; the innings makes {} / {} / {} / {} (10th, 30th, 50th, 70th centile)",
        format.overs,
        if format.running {
            ""
        } else {
            " without running"
        },
        difficulty.target(format),
        100.0 * won as f32 / chases as f32,
        scores[scores.len() / 10],
        scores[scores.len() * 3 / 10],
        scores[scores.len() / 2],
        scores[scores.len() * 7 / 10],
    );
    sides(difficulty, balls / 3, jitter);
    let line: Vec<String> = strokes.iter().map(|(k, c)| format!("{k} {c}")).collect();
    println!("strokes: {}", line.join(", "));
}

/// How evenly the ball goes left and right: for the game's own pick of the
/// stroke, from steps across, then for each side's key.
fn sides(difficulty: Difficulty, balls: usize, jitter: f32) {
    println!("to the left and right, of hits not back past the bowler:");
    for (name, key, across, late) in [
        ("any, stepped left", Key::Any, 0.3, 0.0),
        ("any", Key::Any, 0.0, 0.0),
        ("any, 60 ms late", Key::Any, 0.0, 0.06),
        ("any, stepped right", Key::Any, -0.3, 0.0),
        ("left key", Key::Left, 0.0, 0.0),
        ("right key", Key::Right, 0.0, 0.0),
    ] {
        let mut stance = Stance::new(Hand::Right);
        stance.stand(across, 0.0);
        let mut rng = Rng::new(17);
        let mut inn = Innings::new(difficulty, Hand::Right, 3);
        let (mut middled, mut pulls, mut runs, mut outs) = (0, 0, 0, 0);
        // Left and right, off pace and off spin.
        let mut ways = [[0; 2]; 2];
        for n in 0..balls {
            if n % 60 == 0 {
                inn = Innings::new(difficulty, Hand::Right, 500 + n as u64);
            }
            let d = inn.bowl();
            let shot = ideal_on(&d.flight, &stance, Some(key)).map(|(at, _)| Shot {
                how: Manner::FULL,
                key,
                soft: false,
                pressed: at + late + normal(&mut rng) * jitter,
            });
            let calls = calling(&mut rng);
            let p = inn.play_carefully(&d, stance, shot, calls);
            runs += u32::from(p.outcome.runs());
            outs += u32::from(matches!(p.outcome, Outcome::Out(_)));
            let Some(s) = p.stroked else { continue };
            pulls += u32::from(matches!(s.stroke, Stroke::Pull | Stroke::Hook));
            let Some(hit) = s.hit else { continue };
            middled += u32::from(matches!(hit.contact, Contact::Middled { .. }));
            let way = hit.vel.x.atan2(hit.vel.z);
            if way.abs() > STRAIGHT {
                ways[usize::from(d.bowler == Bowler::Spin)][usize::from(way < 0.0)] += 1;
            }
        }
        let pc = |n: u32, of: u32| 100.0 * n as f32 / of.max(1) as f32;
        let n = balls as u32;
        println!(
            "  {name:20} left {:3.0}% off pace, {:3.0}% off spin  middled {:3.0}%  pulled {:4.1}%  {:5.2} an over  out {:4.1}%",
            pc(ways[0][0], ways[0][0] + ways[0][1]),
            pc(ways[1][0], ways[1][0] + ways[1][1]),
            pc(middled, n),
            pc(pulls, n),
            6.0 * pc(runs, n) / 100.0,
            pc(outs, n),
        );
    }
}
