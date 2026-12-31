//! A contact sheet per stroke, headless: the batter at the press, mid
//! stride, at the ball, following through and finished, seen side-on and
//! from behind the bowler. Then one of the batter waiting: as the bowler
//! runs in, lifting the bat, and ready.
//!
//! cargo run --release -p client --example strokes -- target/strokes

use std::path::{Path, PathBuf};

use glam::{Vec2, Vec3};
use lightrender::{Instance, Offscreen, write_png};

use client::camera::{behind, lens};
use client::frame::{Moment, ground, scene};
use client::people::Look;
use client::swing::Backlift;
use game::ball::Flight;
use game::delivery::{Bowler, Delivery, KEEPER_Z, Length, Line, Style, aim, release};
use game::difficulty::Difficulty;
use game::fielding::placings;
use game::play::play;
use game::rand::Rng;
use game::shot::{Key, Shot, Stroke, fit};
use game::stance::{Hand, Stance};

/// For each stroke, a ball that suits it, (x, z, km/h), and the key a
/// right-hander plays it with.
const SUITED: [(Stroke, f32, f32, f32, Key); 10] = [
    (Stroke::StraightDrive, -0.05, 2.5, 130.0, Key::Right),
    (Stroke::OffDrive, -0.17, 2.5, 130.0, Key::Right),
    (Stroke::CoverDrive, -0.35, 2.5, 130.0, Key::Right),
    (Stroke::SquareDrive, -0.65, 4.0, 130.0, Key::Right),
    (Stroke::SquareCut, -0.55, 8.0, 130.0, Key::Right),
    (Stroke::OnDrive, 0.1, 2.5, 130.0, Key::Left),
    (Stroke::Flick, 0.25, 3.0, 130.0, Key::Left),
    (Stroke::Sweep, 0.2, 2.5, 85.0, Key::Left),
    (Stroke::Pull, 0.0, 10.0, 130.0, Key::Left),
    (Stroke::Hook, 0.0, 11.5, 140.0, Key::Left),
];

const CELL: [u32; 2] = [480, 360];
/// Seconds from the bat meeting the ball.
const MOMENTS: [f32; 5] = [-0.13, -0.06, 0.0, 0.15, 0.5];
/// Seconds from the release, as the batter waits.
const WAITS: [f32; 5] = [-2.5, -1.1, -0.7, -0.5, 0.0];

fn main() {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/strokes".into()),
    );
    let hand = match std::env::args().nth(2).as_deref() {
        Some("left") => Hand::Left,
        _ => Hand::Right,
    };
    std::fs::create_dir_all(&out).expect("the output directory can be made");
    let mut off = Offscreen::new(art::installed(), CELL).expect("a GPU adapter");
    let ground = ground();
    let stance = Stance::new(hand);
    for (stroke, x, z, kmh, key) in SUITED {
        let key = match (key, hand) {
            (Key::Left, Hand::Left) => Key::Right,
            (Key::Right, Hand::Left) => Key::Left,
            (k, _) => k,
        };
        let bowler = if kmh < 100.0 {
            Bowler::Spin
        } else {
            Bowler::Pace
        };
        let ball = aim(
            release(bowler, Default::default()),
            Vec2::new(x * hand.side(), z),
            kmh / 3.6,
            0.0,
            0.0,
        );
        let d = Delivery {
            bowler,
            style: Style::of(bowler),
            length: Length::Full,
            line: Line::Off,
            kmh,
            ball,
            flight: Flight::fly(ball, 0.0, 3.0, |_, b| b.pos.z < KEEPER_Z),
            field: placings(bowler, hand),
            grip: None,
            action: Default::default(),
            overstep: 0.0,
        };
        let Some((at, _)) = fit(&d.flight, &stance, stroke) else {
            println!("{stroke:?}: never reaches the bat");
            continue;
        };
        let press = Shot {
            how: game::shot::Manner::FULL,
            key,
            soft: false,
            pressed: at,
        };
        let played = play(&d, stance, Some(press), Difficulty::Easy, &mut Rng::new(2));
        let chosen = played.stroked.map_or(stroke, |s| s.stroke);
        let Some(hit) = played.bat else {
            println!(
                "{stroke:?}: played {chosen:?}, missed: {:?}",
                played.stroked.map(|s| s.timing)
            );
            continue;
        };
        println!("{stroke:?}: played {chosen:?}, {:?}", played.outcome);
        let moments = MOMENTS.map(|dt| Moment {
            delivery: &d,
            played: Some(&played),
            stance,
            shot: Some((press, chosen)),
            backlift: Backlift::Timed,
            told: None,
            t: hit + dt,
            first_person: false,
            sides: client::nation::Sides::drawn(Default::default(), 0),
            batters: Look::OPENERS,
            still: false,
        });
        let path = out.join(format!("{}-{stroke:?}.png", hand.name().to_lowercase()));
        sheet(&mut off, &ground, hand, &moments, &path);
        if stroke == Stroke::StraightDrive {
            let waits = WAITS.map(|t| Moment {
                played: None,
                shot: None,
                t,
                ..moments[0]
            });
            let path = out.join(format!("{}-waiting.png", hand.name().to_lowercase()));
            sheet(&mut off, &ground, hand, &waits, &path);
        }
    }
}

/// `moments` across, each side-on from the off side, from behind the
/// bowler, and from behind the stumps.
fn sheet(off: &mut Offscreen, ground: &[Instance], hand: Hand, moments: &[Moment], path: &Path) {
    let aspect = off.aspect();
    let off_side = hand.mirror(Vec3::new(-5.5, 1.2, 1.4));
    let views = [
        lens(off_side, Vec3::new(0.0, 0.85, 1.2), aspect, 34.0),
        lens(
            Vec3::new(0.0, 1.6, 9.0),
            Vec3::new(0.0, 0.9, 1.0),
            aspect,
            18.0,
        ),
        behind(aspect),
    ];
    let [w, h] = CELL;
    let cols = moments.len() as u32;
    let mut sheet = vec![0u8; (w * cols * h * views.len() as u32 * 4) as usize];
    for (row, view) in views.iter().enumerate() {
        for (col, m) in moments.iter().enumerate() {
            let rgba = off.render(view, &scene(ground, m, 1.0).draw());
            for y in 0..h {
                let from = (y * w * 4) as usize;
                let to = (((row as u32 * h + y) * w * cols + col as u32 * w) * 4) as usize;
                sheet[to..to + (w * 4) as usize]
                    .copy_from_slice(&rgba[from..from + (w * 4) as usize]);
            }
        }
    }
    write_png(path, [w * cols, h * views.len() as u32], &sheet).expect("the PNG writes");
    println!("{}", path.display());
}
