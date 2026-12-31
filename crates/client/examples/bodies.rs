//! The players close up, headless, one PNG: the batter at the crease, the
//! bowler and the umpire, each from in front, the side and behind.
//!
//! cargo run --release -p client --example bodies -- target/bodies.png

use glam::Vec3;
use lightrender::{Offscreen, write_png};

use client::camera::lens;
use client::frame::{Moment, ground, scene};
use client::nation::{Nation, Sides};
use client::people::{self, Look};
use client::swing::Backlift;
use game::batter::Build;
use game::difficulty::Difficulty;
use game::innings::Innings;
use game::stance::{Hand, Stance};

const SIZE: [u32; 2] = [420, 560];
const ACROSS: usize = 5;

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/bodies.png".into());
    let mut off = Offscreen::new(art::installed(), SIZE).expect("a GPU adapter");
    let aspect = off.aspect();
    let ground = ground();
    let d = Innings::new(Difficulty::Medium, Hand::Right, 3).bowl();
    let stance = Stance::new(Hand::Right);
    let m = Moment {
        delivery: &d,
        played: None,
        stance,
        shot: None,
        backlift: Backlift::Timed,
        told: None,
        t: -2.6,
        first_person: false,
        sides: Sides {
            batting: Nation::Australia,
            fielding: Nation::England,
        },
        batters: [1, 5].map(|place| Look {
            place,
            build: Build::Woman,
        }),
        still: false,
    };
    let field = people::others(&d, None, m.sides, m.batters[1], m.t);
    let n = field.len();
    let bowler = people::bowler(&d, m.t).feet;
    let who = [
        stance.feet(),
        field[n - 1].feet,
        bowler,
        field[n - 2].feet,
        field[4].feet,
    ];
    let [w, h] = SIZE.map(|n| n as usize);
    let mut sheet = vec![0u8; w * ACROSS * h * 3 * 4];
    let scene = scene(&ground, &m, 1.0);
    for (row, way) in [Vec3::Z, Vec3::X, Vec3::NEG_Z].into_iter().enumerate() {
        for (k, feet) in who.iter().enumerate() {
            let at = *feet + Vec3::Y * 0.95;
            let view = lens(at + way * 3.6 + Vec3::Y * 0.3, at, aspect, 34.0);
            let rgba = off.render(&view, &scene.draw());
            for y in 0..h {
                let to = ((row * h + y) * w * ACROSS + k * w) * 4;
                sheet[to..to + w * 4].copy_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]);
            }
        }
    }
    let size = [w * ACROSS, h * 3].map(|n| n as u32);
    write_png(out.as_ref(), size, &sheet).expect("the PNG writes");
}
