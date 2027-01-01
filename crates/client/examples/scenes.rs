//! Stills of the game to PNGs, headless: the ground, the batter's view
//! through a ball, and each replay camera.
//!
//! cargo run --release -p client --example scenes -- target/scenes

use std::path::PathBuf;

use glam::{Vec2, Vec3};
use lightrender::{Offscreen, write_png};

use client::camera::{self, Angle, Eyes, lens};
use client::frame::{Bowling, Moment, Scene, from_the_bowler, ground, head_moved, scene, track};
use client::nation::{Nation, Sides};
use client::people::{Look, run_up};
use client::spell::{Across, BOWLERS, Spell};
use client::stadium;
use client::swing::Backlift;
use game::ball::Flight;
use game::delivery::{Action, Bowler, Delivery, KEEPER_Z, Length, Line, Style, aim, release};
use game::difficulty::Difficulty;
use game::fielding::placings;
use game::innings::Innings;
use game::play::{Outcome, play};
use game::rand::Rng;
use game::shot::{self, Key, Shot, Stroke};
use game::stance::{Hand, Stance};
use game::umpire::Dismissal;

/// Who wears what in the stills.
const SIDES: Sides = Sides {
    batting: Nation::Australia,
    fielding: Nation::WestIndies,
};

fn delivery(bowler: Bowler, x: f32, z: f32, kmh: f32) -> Delivery {
    let ball = aim(
        release(bowler, Default::default()),
        Vec2::new(x, z),
        kmh / 3.6,
        0.6,
        0.1,
    );
    Delivery {
        bowler,
        style: Style::of(bowler),
        length: Length::Full,
        line: Line::Off,
        kmh,
        ball,
        flight: Flight::fly(ball, 0.0, 3.0, |_, b| b.pos.z < KEEPER_Z),
        field: placings(bowler, Hand::Right),
        grip: None,
        action: Default::default(),
        overstep: 0.0,
    }
}

fn main() {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/scenes".into()),
    );
    std::fs::create_dir_all(&out).expect("the output directory can be made");
    let size = [1280, 720];
    let mut off = Offscreen::new(art::installed(), size).expect("a GPU adapter");
    let aspect = off.aspect();
    let ground = ground();
    let mut shoot = |name: &str, view: &lightrender::View, s: &Scene| {
        let rgba = off.render(view, &s.draw());
        let path = out.join(format!("{name}.png"));
        write_png(&path, size, &rgba).expect("the PNG writes");
        println!("{}", path.display());
    };

    let d = delivery(Bowler::Pace, -0.1, 2.6, 132.0);
    let stance = Stance::new(Hand::Right);
    let still = |t: f32, played, shot, fp| Moment {
        delivery: &d,
        played,
        stance,
        shot,
        backlift: Backlift::Timed,
        told: None,
        t,
        first_person: fp,
        sides: SIDES,
        batters: Look::OPENERS,
        still: false,
    };

    // The ground from the menu's orbit.
    let m = still(-3.0, None, None, false);
    shoot(
        "ground",
        &camera::orbit(1.0, aspect),
        &scene(&ground, &m, 1.0),
    );

    // Through the batter's eyes: the run-up, the ball on its way.
    for (name, t) in [
        ("eyes-runup", -1.2),
        ("eyes-release", 0.0),
        ("eyes-flight", 0.3),
    ] {
        let m = still(t, None, None, true);
        let mut eyes = Eyes::new();
        for _ in 0..60 {
            track(&mut eyes, &m, 1.0 / 60.0);
        }
        shoot(
            name,
            &eyes.view(&stance, head_moved(&m), aspect),
            &scene(&ground, &m, 1.0),
        );
    }

    // A straight drive, pressed on time: at contact and after.
    let stroke = Stroke::StraightDrive;
    let cross = d
        .flight
        .crossing(stroke.spec().contact_z + stance.down(), 0.0)
        .expect("it reaches the bat");
    let lead = shot::lead(stroke);
    let press = Shot {
        how: game::shot::Manner::FULL,
        key: Key::Right,
        soft: false,
        pressed: cross - lead,
    };
    let played = play(&d, stance, Some(press), Difficulty::Easy, &mut Rng::new(2));
    println!("drive: {:?}, dead at {:.2}s", played.outcome, played.dead);
    let bat_t = played.bat.expect("the drive meets it");
    for (name, t) in [
        ("eyes-backlift", bat_t - 0.12),
        ("eyes-contact", bat_t),
        ("eyes-after", bat_t + 0.4),
    ] {
        let m = still(t, Some(&played), Some((press, stroke)), true);
        let mut eyes = Eyes::new();
        for _ in 0..60 {
            track(&mut eyes, &m, 1.0 / 60.0);
        }
        shoot(
            name,
            &eyes.view(&stance, head_moved(&m), aspect),
            &scene(&ground, &m, 1.0),
        );
    }
    for (name, angle, t) in [
        ("replay-broadcast-runup", Angle::Broadcast, -0.4),
        ("replay-broadcast", Angle::Broadcast, bat_t),
        ("replay-chase", Angle::Chase, bat_t + 1.0),
        (
            "replay-chase-late",
            Angle::Chase,
            (bat_t + 3.0).min(played.dead),
        ),
    ] {
        let m = still(t, Some(&played), Some((press, stroke)), false);
        shoot(
            name,
            &camera::replay(angle, &played, t, played.path.at(t), false, aspect),
            &scene(&ground, &m, 1.0),
        );
    }

    // Left alone on off stump: bowled, side on.
    let off_stump = delivery(Bowler::Pace, -0.12, 3.0, 138.0);
    let gone = play(
        &off_stump,
        stance,
        None,
        Difficulty::Medium,
        &mut Rng::new(1),
    );
    println!("left alone: {:?}", gone.outcome);
    if let Some(ts) = gone.stumps {
        let m = Moment {
            delivery: &off_stump,
            played: Some(&gone),
            stance,
            shot: None,
            backlift: Backlift::Timed,
            told: None,
            t: ts + 0.15,
            first_person: false,
            sides: SIDES,
            batters: Look::OPENERS,
            still: false,
        };
        shoot(
            "replay-bowled",
            &camera::replay(
                Angle::SideOn,
                &gone,
                ts + 0.15,
                gone.path.at(ts + 0.15),
                false,
                aspect,
            ),
            &scene(&ground, &m, 1.0),
        );
    }

    // Close on the bowler's action and on the batter in the stance.
    for (name, t) in [
        ("bowler-gather", -0.3),
        ("bowler-release", 0.0),
        ("bowler-follow", 0.35),
    ] {
        let m = still(t, None, None, false);
        let view = lens(
            Vec3::new(7.0, 1.8, 20.0),
            Vec3::new(-0.5, 1.4, 19.2),
            aspect,
            30.0,
        );
        shoot(name, &view, &scene(&ground, &m, 1.0));
    }
    let view = lens(
        Vec3::new(-2.6, 1.5, 2.9),
        Vec3::new(0.0, 1.0, 1.2),
        aspect,
        36.0,
    );
    let m = still(-1.0, None, None, false);
    shoot("batter-stance", &view, &scene(&ground, &m, 1.0));
    let m = still(bat_t, Some(&played), Some((press, stroke)), false);
    let view = lens(
        Vec3::new(-4.0, 1.5, 3.5),
        Vec3::new(0.0, 0.9, 1.2),
        aspect,
        35.0,
    );
    shoot("batter-contact", &view, &scene(&ground, &m, 1.0));

    // A catch in the field: the moment it is taken, and held up after.
    let caught = (0..400u64).find_map(|seed| {
        let mut innings = Innings::new(Difficulty::Medium, Hand::Right, seed);
        let d = innings.bowl();
        let (ideal, _) = shot::ideal(&d.flight, &stance)?;
        let shot = Shot {
            how: game::shot::Manner::FULL,
            key: Key::ALL[seed as usize % 2],
            soft: false,
            pressed: ideal - 0.32,
        };
        let p = innings.play(&d, stance, Some(shot));
        matches!(p.outcome, Outcome::Out(Dismissal::Caught { by }) if by != 0)
            .then_some((d, p, shot))
    });
    if let Some((d, p, press)) = caught {
        let c = p.chase.expect("someone ran to it");
        let stroke = p.stroked.expect("it was hit").stroke;
        let ball = p.path.at(c.arrive);
        let across = (ball - c.from).cross(Vec3::Y).normalize_or(Vec3::X);
        for (name, t) in [("catch-taken", c.arrive), ("catch-held", c.arrive + 1.0)] {
            let m = Moment {
                delivery: &d,
                played: Some(&p),
                stance,
                shot: Some((press, stroke)),
                backlift: Backlift::Timed,
                told: None,
                t,
                first_person: false,
                sides: SIDES,
                batters: Look::OPENERS,
                still: false,
            };
            let view = lens(
                Vec3::new(ball.x, 1.3, ball.z) + across * 5.5,
                Vec3::new(ball.x, 1.1, ball.z),
                aspect,
                35.0,
            );
            shoot(name, &view, &scene(&ground, &m, 1.0));
        }
    }
    let _ = stadium::environment();

    // What a player who bowls sees, from the mark to the ball being hit.
    let actions = [
        ("right-over", Action::default()),
        (
            "left-around",
            Action {
                arm: Hand::Left,
                around: true,
            },
        ),
    ];
    for (side, action) in actions {
        for bowler in [0, 4] {
            let mut innings = Innings::new(Difficulty::Easy, Hand::Right, 3);
            let mut spell = Spell::new(3);
            spell.change(bowler);
            spell.action = action;
            let d = spell.bowl(&mut innings, Difficulty::Easy, Some(0.0));
            let (shot, played) = spell.bot.bat(&mut innings, &d, stance);
            let stroke = played.stroked.map(|s| s.stroke);
            let (_, run) = run_up(d.bowler);
            let hit = played.bat.unwrap_or(0.6);
            for (name, t) in [
                ("mark", -run - 0.3),
                ("run", -run / 2.0),
                ("gather", -0.3),
                ("release", 0.0),
                ("contact", hit),
                ("after", hit + 1.0),
            ] {
                let m = Moment {
                    delivery: &d,
                    played: Some(&played),
                    stance,
                    shot: shot.zip(stroke),
                    ..still(t, None, None, false)
                };
                for (view, within) in [("first", true), ("third", false)] {
                    let mut eyes = Eyes::new();
                    let mut picture = None;
                    let bowling = Bowling {
                        within,
                        spot: Some(spell.spot),
                        across: Across::there(d.action.lane()),
                        zoomed: 0.0,
                        widened: 0.0,
                    };
                    for _ in 0..60 {
                        let how = [1.0 / 60.0, aspect, 1.0];
                        picture = Some(from_the_bowler(&mut eyes, &ground, &m, &bowling, how));
                    }
                    let (seen, s) = picture.expect("it was drawn");
                    let kind = BOWLERS[bowler].0;
                    shoot(&format!("bowl-{view}-{kind}-{side}-{name}"), &seen, &s);
                }
            }
        }
    }
}
