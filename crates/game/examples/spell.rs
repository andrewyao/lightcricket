//! How a player's bowling plays out: runs an over, wickets, extras and the
//! share of matches won, by level, bowler, and way of bowling.
//!
//! cargo run --release -p game --example spell -- [matches] [overs]
//! cargo run --release -p game --example spell -- fields [matches]

use game::bot::Bot;
use game::delivery::{ATTACK, Bowler, LATEST, Release, Style, aims};
use game::difficulty::Difficulty;
use game::fielding::Does;
use game::innings::{Format, Innings, Status};
use game::play::Outcome;
use game::rand::{Rng, normal};
use game::stance::{Hand, Stance};
use glam::Vec2;

/// A person's spread on the moment to let go, in seconds.
const JITTER: f32 = 0.045;

/// How a player bowls.
#[derive(Copy, Clone, Debug)]
enum Way {
    /// On time, mixing the grips and the good spots.
    Mixed,
    /// The same grip at the same spot, every ball.
    Same(usize, Vec2),
    /// Mixed, but this much late or early.
    Off(f32),
    /// One grip at the good spots, to a field set for a ball that does this.
    To(usize, Does),
}

/// Good places to pitch it.
fn spots(kind: Bowler) -> &'static [Vec2] {
    const PACE: [Vec2; 4] = [
        Vec2::new(-0.2, 5.5),
        Vec2::new(-0.05, 1.0),
        Vec2::new(-0.3, 6.5),
        Vec2::new(0.0, 9.5),
    ];
    const SPIN: [Vec2; 3] = [
        Vec2::new(-0.1, 4.0),
        Vec2::new(-0.25, 4.5),
        Vec2::new(0.05, 3.5),
    ];
    match kind {
        Bowler::Pace => &PACE,
        Bowler::Spin => &SPIN,
    }
}

#[derive(Default)]
struct Tally {
    balls: f32,
    runs: f32,
    wickets: f32,
    extras: f32,
    won: f32,
}

fn bowl(level: Difficulty, style: &'static Style, way: Way, matches: u64, overs: u8) -> Tally {
    let format = Format {
        overs,
        running: true,
    };
    let mut sum = Tally::default();
    for seed in 0..matches {
        let mut rng = Rng::new(seed + 77);
        let mut innings = Innings::defending(format, level, Hand::Right, style, seed);
        let mut bot = Bot::new(seed);
        while innings.status() == Status::Batting {
            let any = |rng: &mut Rng, n: usize| ((rng.unit() * n as f32) as usize).min(n - 1);
            let (grip, spot) = match way {
                Way::Same(grip, spot) => (grip, spot),
                Way::To(grip, _) => {
                    let spots = spots(style.kind);
                    (grip, spots[any(&mut rng, spots.len())])
                }
                _ => {
                    let spots = spots(style.kind);
                    (
                        any(&mut rng, style.grips.len()),
                        spots[any(&mut rng, spots.len())],
                    )
                }
            };
            let off = if let Way::Off(by) = way { by } else { 0.0 };
            let release = Release {
                spot,
                grip: &style.grips[grip],
                action: Default::default(),
                late: Some((off + normal(&mut rng) * JITTER).min(LATEST)),
            };
            let field = match way {
                Way::To(_, does) => Some(innings.field_against(does, release.action)),
                _ => None,
            };
            let mut d = innings.release(release, level.release_window());
            d.field = field.unwrap_or(d.field);
            let (_, p) = bot.bat(&mut innings, &d, Stance::new(Hand::Right));
            sum.balls += 1.0;
            sum.runs += f32::from(p.outcome.runs());
            sum.wickets += f32::from(u8::from(matches!(p.outcome, Outcome::Out(_))));
            sum.extras += f32::from(u8::from(p.extra.is_some()));
        }
        sum.won += f32::from(u8::from(innings.status() == Status::Lost));
    }
    sum
}

fn line(name: &str, t: &Tally, matches: u64) -> String {
    format!(
        "  {name:34} {:5.1} an over  wicket every {:5.1}  extras {:4.1}%  won {:3.0}%\n",
        t.runs * 6.0 / t.balls,
        t.balls / t.wickets.max(1.0),
        100.0 * t.extras / t.balls,
        100.0 * t.won / matches as f32,
    )
}

/// The lines for one bowler at one level.
fn spell(level: Difficulty, style: &'static Style, matches: u64, overs: u8) -> String {
    let tell = |name: &str, way: Way| line(name, &bowl(level, style, way, matches, overs), matches);
    let mut out = tell(style.name, Way::Mixed);
    out += &tell("  0.1 s late", Way::Off(0.1));
    out += &tell("  0.15 s early", Way::Off(-0.15));
    // The best of every ball bowled over and over.
    let few = (matches / 5).max(1);
    let mut best: Option<(f32, String, Way)> = None;
    for (g, grip) in style.grips.iter().enumerate() {
        let shortest = aims(style.kind).1[1];
        let lengths = [0.8, 2.5, 4.0, 5.5, 7.0, 9.0, 11.0];
        for z in lengths.into_iter().filter(|&z| z <= shortest) {
            for x in [-0.6, -0.3, -0.1, 0.1, 0.3] {
                let way = Way::Same(g, Vec2::new(x, z));
                let won = bowl(level, style, way, few, overs).won;
                if best.as_ref().is_none_or(|b| won > b.0) {
                    best = Some((won, format!("  only {} at {x}, {z}", grip.name), way));
                }
            }
        }
    }
    // Again, or the luckiest would look the best.
    best.map_or(out.clone(), |(_, name, way)| out + &tell(&name, way))
}

/// What each grip gives away to each field: runs an over, and balls a wicket.
fn grid(level: Difficulty, style: &'static Style, matches: u64, overs: u8) -> String {
    let mut out = format!("{}\n", style.name);
    for (g, grip) in style.grips.iter().enumerate() {
        let own = Does::of(grip, Default::default(), Hand::Right);
        out += &format!("  {:13}", grip.name);
        for does in Does::ALL {
            let t = bowl(level, style, Way::To(g, does), matches, overs);
            let mark = if does == own { '*' } else { ' ' };
            out += &format!(
                "  {does:?}{mark} {:4.1}/{:4.1} {:3.0}%",
                t.runs * 6.0 / t.balls,
                t.balls / t.wickets.max(1.0),
                100.0 * t.won / matches as f32,
            );
        }
        out += "\n";
    }
    out
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("fields") {
        let matches = std::env::args().nth(2).and_then(|n| n.parse().ok());
        std::thread::scope(|s| {
            for h in ATTACK.each_ref().map(|style| {
                s.spawn(move || grid(Difficulty::Medium, style, matches.unwrap_or(800), 5))
            }) {
                print!("{}", h.join().expect("a grid"));
            }
        });
        return;
    }
    let mut args = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse::<u64>().ok());
    let matches = args.next().unwrap_or(200);
    let overs = args.next().unwrap_or(2) as u8;
    std::thread::scope(|s| {
        let levels = Difficulty::ALL.map(|level| {
            (
                level,
                ATTACK
                    .each_ref()
                    .map(|style| s.spawn(move || spell(level, style, matches, overs))),
            )
        });
        for (level, spells) in levels {
            println!("{level:?}");
            for lines in spells {
                print!("{}", lines.join().expect("a spell is bowled"));
            }
        }
    });
}
