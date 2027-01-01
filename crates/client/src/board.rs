//! The scoreboard: the words on the white sight screens, and how they are laid
//! out. The score is shown nowhere else.

use std::f32::consts::PI;

use glam::Vec3;
use lightrender::{Instance, Shape};

use art::{letters, surface};
use game::ground::{MID, SCREEN_SIZE, SCREENS};
use game::innings::{Entry, Innings, Status};
use game::play::{Extra, Outcome};

use crate::cards;
use crate::session::{Person, Phase, Session};

/// The screens stand this far from the middle of the ground, one behind each
/// end, and are this big.
pub const AWAY: f32 = SCREENS;
pub const SIZE: Vec3 = Vec3::new(SCREEN_SIZE.x, SCREEN_SIZE.y, 0.6);
/// The words keep this far in from the sides, and above this height. The
/// bowler's arm, and nearly every ball, crosses only the plain part below.
const MARGIN: f32 = 0.5;
pub const WORDS_FROM: f32 = 6.2;
const WORDS_TO: f32 = 11.95;

/// What the scoreboard says, a line or a part of a line each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// The batting side, the runs and the wickets.
    pub score: String,
    pub overs: String,
    pub target: String,
    /// What it will take, or how it ended.
    pub need: String,
    /// The two who are in, the one facing marked.
    pub batters: Vec<String>,
    /// Who bowls, their wickets and their runs.
    pub bowler: String,
    /// What came of each ball of this over.
    pub balls: Vec<String>,
}

impl Words {
    pub fn of(s: &Session, now: f64) -> Words {
        let (batting, fielding) = (s.sides.batting, s.sides.fielding);
        // The score is not what there is to look at while somebody is chosen.
        let choosing = s.choosing() || matches!(s.phase, Phase::NextBatter { .. });
        if choosing
            || matches!(
                s.phase,
                Phase::Menu
                    | Phase::Toss { .. }
                    | Phase::Poses
                    | Phase::Calibrate { .. }
                    | Phase::Practice { .. }
            )
        {
            return Words {
                score: format!("{} V {}", batting.code(), fielding.code()),
                need: "LIGHT CRICKET".to_owned(),
                ..Words::default()
            };
        }
        let i = s.scoreboard(now);
        let need = match i.status() {
            Status::Batting => need(i),
            Status::Won => format!("{} WIN", batting.name()),
            Status::Closed => match s.won().and_then(|w| w.team()) {
                Some(team) => format!("{} WIN", s.side(team).name()),
                None => "INNINGS OVER".to_owned(),
            },
            Status::Lost => match (s.innings_to_play(), i.needed()) {
                (2.., Some(1)) => "MATCH TIED".to_owned(),
                (1, Some(1)) if !s.bowling() => "1 RUN SHORT".to_owned(),
                (1, n) if !s.bowling() => format!("{} RUNS SHORT", n.unwrap_or(0)),
                _ => format!("{} WIN", fielding.name()),
            },
        };
        let target = match i.status() {
            Status::Closed => s.to_chase().filter(|&t| t > 0),
            _ => i.target,
        };
        Words {
            score: format!("{} {}", batting.code(), score(i)),
            overs: overs(i).to_uppercase(),
            target: target.map_or_else(String::new, |t| format!("TARGET {t}")),
            need: need.to_uppercase(),
            batters: batters(s, i),
            bowler: format!("{} {}", s.delivery.style.name.to_uppercase(), figures(s, i)),
            balls: s.this_over(now).iter().map(|&o| ball(o)).collect(),
        }
    }

    /// For a screen reader, which can't see the board.
    pub fn spoken(&self) -> String {
        format!("{}. {}. {}", self.score, self.overs, self.need)
    }
}

/// Those in, in the order they came: each keeps their place on the board, and
/// the mark goes to whoever faces.
fn batters(s: &Session, i: &Innings) -> Vec<String> {
    let [(facing, _), (other, _)] = s.in_now();
    let card = i.batting_card();
    [facing.min(other), facing.max(other)]
        .into_iter()
        .filter_map(|k| {
            let mark = if k == facing { ">" } else { " " };
            let score = card.get(k)?.score();
            Some(format!("{mark} {} {score}", cards::letter(k)))
        })
        .collect()
}

/// What the bowler has taken for what: 2-8.
fn figures(s: &Session, i: &Innings) -> String {
    i.bowling_card()
        .iter()
        .find(|b| b.style.name == s.delivery.style.name)
        .map_or_else(|| "0-0".to_owned(), |b| format!("{}-{}", b.wickets, b.runs))
}

fn score(i: &Innings) -> String {
    format!("{}/{}", i.runs, i.wickets)
}

fn overs(i: &Innings) -> String {
    format!("{}.{}/{} ov", i.balls / 6, i.balls % 6, i.format.overs)
}

/// What the side batting still has to do, or how long it has left.
pub fn need(i: &Innings) -> String {
    let left = i.balls_left();
    let balls = if left == 1 { "ball" } else { "balls" };
    match i.needed() {
        Some(0) => String::new(),
        Some(needed) => format!("Need {needed} from {left} {balls}"),
        None => format!("{left} {balls} left"),
    }
}

fn ball(e: Entry) -> String {
    let runs = e.outcome.runs();
    let extra = match e.extra {
        Some(Extra::NoBall) => "NB",
        Some(Extra::Wide) => "WD",
        None => "",
    };
    match e.outcome {
        Outcome::Out(_) => "W".to_owned(),
        _ if extra.is_empty() => runs.to_string(),
        // What was run or hit off it, besides the one it costs.
        _ if runs > 0 => format!("{extra}{runs}"),
        _ => extra.to_owned(),
    }
}

/// Some text on a screen: `size` metres tall, `y` up, and starting `x` along
/// from the middle, to the reader's right.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    text: String,
    x: f32,
    y: f32,
    size: f32,
}

impl Line {
    fn width(text: &str) -> f32 {
        text.chars().map(letters::advance).sum()
    }

    fn left(text: &str, x: f32, y: f32, size: f32) -> Line {
        Line {
            text: text.to_owned(),
            x,
            y,
            size,
        }
    }

    fn right(text: &str, x: f32, y: f32, size: f32) -> Line {
        Line::left(text, x - Line::width(text) * size, y, size)
    }

    fn centred(text: &str, y: f32, size: f32) -> Line {
        Line::left(text, -Line::width(text) * size / 2.0, y, size)
    }
}

/// How tall the words are, in metres: the score, what is needed, the rest.
const BIG: f32 = 2.2;
const MIDDLE: f32 = 1.2;
const SMALL: f32 = 1.05;

fn lines(w: &Words) -> Vec<Line> {
    let edge = SIZE.x / 2.0 - MARGIN;
    if w.overs.is_empty() {
        return vec![
            Line::centred(&w.score, 9.9, BIG),
            Line::centred(&w.need, 7.4, MIDDLE),
        ];
    }
    let mut out = vec![
        Line::left(&w.score, -edge, WORDS_TO - BIG / 2.0, BIG),
        Line::right(&w.overs, edge, WORDS_TO - SMALL / 2.0, SMALL),
        Line::right(&w.target, edge, WORDS_TO - BIG + SMALL / 2.0, SMALL),
        Line::centred(&w.need, 9.05, MIDDLE),
        Line::left(&w.bowler, -edge, WORDS_FROM + SMALL / 2.0, SMALL),
    ];
    for (batter, x) in w.batters.iter().zip([-edge, 1.0]) {
        out.push(Line::left(batter, x, 7.85, SMALL));
    }
    // Each ball in its own place, so that the over fills up from the left.
    let step = 1.5;
    // Of an over with extras, the last six.
    let shown = &w.balls[w.balls.len().saturating_sub(6)..];
    for (k, ball) in shown.iter().enumerate() {
        let x = edge - (6 - k) as f32 * step + step / 2.0;
        let size = SMALL.min(0.9 * step / Line::width(ball).max(0.1));
        let x = x - Line::width(ball) * size / 2.0;
        out.push(Line::left(ball, x, WORDS_FROM + SMALL / 2.0, size));
    }
    out
}

/// How dark the words are at `now`: pale while the ball is live, for the
/// batter to see it against whatever part of the screen it crosses.
fn ink(s: &Session, now: f64) -> u8 {
    let t = s.ball_time(now);
    let share = match (&s.phase, &s.played) {
        (Phase::Replay { .. }, _) => 0.0,
        (Phase::Ball, Some(p)) if t > 0.0 => (t - p.dead) / 0.3,
        (Phase::Ball, _) => (-0.2 - t) / 0.4,
        _ => 1.0,
    };
    (share.clamp(0.0, 1.0) * f32::from(letters::FULL)).round() as u8
}

/// A phone held upright, looking from behind the batter: the notch and the
/// pause button cover the top of the board and its right-hand corner.
pub fn covered(person: Person, aspect: f32) -> bool {
    person == Person::Third && aspect < 1.0
}

/// The words made smaller, and moved to the left and down, to be clear of both.
fn lowered(lines: &mut [Line]) {
    const SCALE: f32 = 0.88;
    const TO: f32 = 8.3;
    let edge = SIZE.x / 2.0 - MARGIN;
    for l in lines {
        l.x = (l.x + edge) * SCALE - edge;
        l.y = TO - (WORDS_TO - l.y) * SCALE;
        l.size *= SCALE;
    }
}

/// How thick a letter's tile is: too thin for its edges to show.
const TILE: f32 = 1e-5;

/// The letters on both screens at `now`, lower down if the top is `covered`.
pub fn letters(s: &Session, now: f64, covered: bool) -> Vec<Instance> {
    let mut lines = lines(&Words::of(s, now));
    if covered {
        lowered(&mut lines);
    }
    let ink = ink(s, now);
    let mut out = Vec::new();
    // The screen behind the bowler is read looking along +Z, where +X is to
    // the left; the other the other way.
    for (end, yaw) in [(1.0, 0.0), (-1.0, PI)] {
        let z = MID + end * (AWAY - SIZE.z / 2.0 - 0.02);
        for line in &lines {
            let mut x = line.x;
            for c in line.text.chars() {
                let wide = letters::advance(c) * line.size;
                if let Some(colour) = letters::colour(c, ink) {
                    // A star is small, and up beside its figure.
                    let (tall, up) = if c == '*' { (0.5, 0.22) } else { (1.0, 0.0) };
                    let at = Vec3::new(-end * (x + wide / 2.0), line.y + up * line.size, z);
                    let size = Vec3::new(wide, tall * line.size, TILE);
                    out.push(
                        Instance::new(Shape::Box, at, size, yaw, colour)
                            .with_surface(surface::LETTER),
                    );
                }
                x += wide;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{self, Eyes};
    use crate::nation::{Nation, Sides};
    use crate::people;
    use crate::session::{Input, Players};
    use game::delivery::{Bowler, Delivery};
    use game::difficulty::Difficulty;
    use game::shot::{self, Key};
    use game::stance::{Hand, Stance};

    fn game(players: Players, seed: u64) -> Session {
        let mut s = Session::new(seed);
        s.input(Input::Players(players), 0.0);
        s.input(Input::Nation(Nation::Australia), 0.0);
        s.open(0.0);
        s
    }

    /// Plays on from `now` until the phase is `until`, well or not at all,
    /// calling `see` every tenth of a second.
    fn play(
        s: &mut Session,
        now: &mut f64,
        well: bool,
        until: Phase,
        mut see: impl FnMut(&Session, f64),
    ) {
        while s.phase != until {
            *now += 0.1;
            s.tick_on(*now);
            if matches!(s.phase, Phase::Replay { .. }) {
                s.input(Input::Go, *now);
            }
            let ideal = shot::ideal(&s.delivery.flight, &s.stance);
            if let Some((at, _)) = ideal
                && well
                && s.played.is_none()
                && s.ball_time(*now) >= at
            {
                let key = Key::Any;
                s.input(Input::Shot { key, soft: false }, s.release + f64::from(at));
            }
            see(s, *now);
        }
    }

    #[test]
    fn a_game_starts_with_what_is_needed_and_no_balls() {
        let mut s = game(Players::One, 4);
        s.sides.fielding = Nation::Bangladesh;
        let target = s.innings.target.expect("a chase");
        let want = Words {
            score: "AUS 0/0".to_owned(),
            overs: "0.0/2 OV".to_owned(),
            target: format!("TARGET {target}"),
            need: format!("NEED {target} FROM 12 BALLS"),
            batters: vec!["> A 0*".to_owned(), "  B 0*".to_owned()],
            bowler: "OPENING QUICK 0-0".to_owned(),
            balls: vec![],
        };
        assert_eq!(Words::of(&s, 0.1), want);
    }

    #[test]
    fn it_keeps_up_with_every_ball_of_both_innings() {
        for well in [true, false] {
            let mut s = game(Players::Two, 9);
            let mut now = 0.0;
            let mut said = Vec::new();
            let mut see = |s: &Session, now: f64| {
                let w = Words::of(s, now);
                if matches!(s.phase, Phase::NextBatter { .. }) {
                    assert_eq!(w.need, "LIGHT CRICKET", "no score over the card");
                    return;
                }
                let i = s.scoreboard(now);
                // A ball counts from the moment it is dead.
                let live = s.phase == Phase::Ball
                    && s.played.as_ref().is_some_and(|p| s.ball_time(now) < p.dead);
                assert_eq!(i.balls, s.innings.balls - u8::from(live));
                assert!(w.score.ends_with(&format!(" {}/{}", i.runs, i.wickets)));
                // The balls shown are the bowler's own over, to its end.
                let shown = w.balls.len();
                assert!(
                    usize::from(i.balls) % 6 == shown % 6,
                    "{shown} of {}",
                    i.balls
                );
                let last = i.log.iter().rev().take(shown).rev().map(|&o| ball(o));
                assert_eq!(w.balls, last.collect::<Vec<_>>());
                if said.last() != Some(&w) {
                    said.push(w);
                }
            };
            play(&mut s, &mut now, well, Phase::Break, &mut see);
            let first = s.innings.clone();
            let w = Words::of(&s, now);
            assert_eq!(w.need, "INNINGS OVER");
            assert_eq!(w.target, format!("TARGET {}", first.runs + 1));
            s.open(now);
            let w = Words::of(&s, now);
            assert_eq!(w.score, format!("{} 0/0", s.sides.batting.code()));
            assert_eq!(w.need, format!("NEED {} FROM 12 BALLS", first.runs + 1));
            play(&mut s, &mut now, well, Phase::Over, &mut see);
            let w = Words::of(&s, now);
            let side = |n: Nation| format!("{} WIN", n.name().to_uppercase());
            let end = match s.innings.status() {
                Status::Won => side(s.sides.batting),
                _ if s.innings.runs == first.runs => "MATCH TIED".to_owned(),
                _ => side(s.sides.fielding),
            };
            assert_eq!(w.need, end, "{}", s.result());
            if well {
                // A whole over stands until the next bowler runs in.
                let whole = said.iter().position(|w| w.balls.len() == 6).unwrap();
                assert!(said[whole].bowler.starts_with("OPENING QUICK 0-"));
                assert_eq!(said[whole + 1].bowler, "OFF-SPINNER 0-0");
                assert!(said[whole + 1].balls.is_empty());
            } else {
                assert!(said.iter().any(|w| w.balls.contains(&"W".to_owned())));
            }
        }
    }

    #[test]
    fn a_lost_chase_says_how_far_short() {
        let mut s = game(Players::One, 4);
        let mut now = 0.0;
        play(&mut s, &mut now, false, Phase::Over, |_, _| {});
        let short = s.innings.needed().unwrap();
        assert_eq!(Words::of(&s, now).need, format!("{short} RUNS SHORT"));
        s.input(Input::Back, now);
        let menu = Words::of(&s, now);
        assert!(menu.score.starts_with("AUS V "), "{}", menu.score);
        assert!(menu.overs.is_empty());
    }

    #[test]
    fn the_longest_words_fit_and_leave_the_ball_s_part_plain() {
        for side in Nation::ALL {
            for need in [
                "NEED 200 FROM 60 BALLS".to_owned(),
                format!("{} WIN", side.name().to_uppercase()),
            ] {
                let w = Words {
                    score: format!("{} 200/10", side.code()),
                    overs: "10.0/10 OV".to_owned(),
                    target: "TARGET 200".to_owned(),
                    need,
                    batters: vec!["> A 100*".to_owned(), "  K 100*".to_owned()],
                    bowler: "OPENING QUICK 4-36".to_owned(),
                    balls: vec!["W".to_owned(); 6],
                };
                let boxes: Vec<_> =
                    lines(&w)
                        .iter()
                        .map(|l| {
                            assert!(l.text.chars().all(|c| {
                                c == ' ' || letters::colour(c, letters::FULL).is_some()
                            }));
                            let half = l.size / 2.0;
                            let to = l.x + Line::width(&l.text) * l.size;
                            ([l.x, l.y - half], [to, l.y + half], l.text.clone())
                        })
                        .collect();
                let edge = SIZE.x / 2.0 - MARGIN + 1e-3;
                for (k, (lo, hi, text)) in boxes.iter().enumerate() {
                    assert!(lo[0] >= -edge && hi[0] <= edge, "{text}");
                    assert!(lo[1] >= WORDS_FROM - 1e-3 && hi[1] <= WORDS_TO + 1e-3);
                    for (l, h, other) in &boxes[k + 1..] {
                        let apart = (0..2).any(|d| hi[d] <= l[d] + 1e-3 || h[d] <= lo[d] + 1e-3);
                        assert!(apart, "{text} over {other}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_bowling_hand_stays_below_the_words_in_both_views() {
        art::installed();
        let z = MID + AWAY - SIZE.z / 2.0;
        for hand in [Hand::Right, Hand::Left] {
            for forward in [-1, 0, 4] {
                let mut stance = Stance::new(hand);
                stance.nudge(0, forward);
                for eye in [stance.eyes(), camera::behind(1.0).eye] {
                    for kind in [Bowler::Pace, Bowler::Spin] {
                        let rng = &mut game::rand::Rng::new(1);
                        let d = Delivery::bowl(rng, Difficulty::Easy, kind, hand);
                        for k in 0..=80 {
                            let p = people::ball_in_hand(&d, -0.05 * k as f32);
                            let on = eye + (p - eye) * ((z - eye.z) / (p.z - eye.z));
                            assert!(on.y + 0.3 < WORDS_FROM, "{kind:?} {k}: {on}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_words_are_pale_from_the_release_until_the_ball_is_dead() {
        let mut s = game(Players::One, 4);
        let at = |s: &Session, t: f32| ink(s, s.release + f64::from(t));
        assert_eq!(at(&s, -1.0), letters::FULL);
        assert_eq!(at(&s, -0.15), 0);
        assert_eq!(at(&s, 0.5), 0);
        let release = s.release;
        s.tick(release + 0.3);
        s.tick(release + 1.5);
        let dead = s.played.as_ref().expect("it has gone by").dead;
        assert_eq!(at(&s, dead - 0.01), 0);
        assert_eq!(at(&s, dead + 0.35), letters::FULL);
    }

    /// The words keep clear of the pause button, and of an iPhone's notch.
    #[test]
    fn nothing_covers_the_words_on_a_tv_a_desk_or_a_phone() {
        let mut s = game(Players::One, 4);
        s.sides.batting = Nation::Zimbabwe;
        let z = MID + AWAY - SIZE.z / 2.0;
        for (size, notch) in [
            ([1920, 1080], 0.0),
            ([1440, 789], 0.0),
            ([1280, 720], 0.0),
            ([844, 390], 0.0),
            ([768, 1024], 0.0),
            ([390, 844], 0.0),
            ([390, 844], 59.0),
            ([440, 956], 62.0),
            ([375, 667], 20.0),
        ] {
            let aspect = size[0] as f32 / size[1] as f32;
            let views = [
                (
                    Person::First,
                    Eyes::new().view(&s.stance, Vec3::ZERO, aspect),
                ),
                (
                    Person::Third,
                    camera::from_behind(None, Vec3::ZERO, false, aspect),
                ),
            ];
            for (person, view) in views {
                let mut lines = lines(&Words::of(&s, 0.1));
                if covered(person, aspect) {
                    lowered(&mut lines);
                }
                for l in &lines {
                    let half = l.size / 2.0;
                    let at = |x: f32, y: f32| view.project(Vec3::new(-x, y, z), size).unwrap();
                    let [left, top] = at(l.x, l.y + half);
                    let [right, _] = at(l.x + Line::width(&l.text) * l.size, l.y - half);
                    let what = format!("{:?} {person:?} {size:?}", l.text);
                    assert!(left > 0.0 && right < size[0] as f32, "{what}");
                    assert!(top > notch, "{what}");
                    assert!(
                        right < size[0] as f32 - 68.0 || top > notch + 68.0,
                        "{what}"
                    );
                }
            }
        }
    }

    #[test]
    fn both_screens_read_the_right_way_round() {
        let mut s = game(Players::One, 4);
        s.sides = Sides::drawn(Nation::Australia, 0);
        s.difficulty = Difficulty::Easy;
        let all = letters(&s, 0.0, false);
        let (far, near) = all.split_at(all.len() / 2);
        let at = |i: &Instance| i.model.transform_point3(Vec3::ZERO);
        // Looking down the pitch +X is to the left; looking back, the right.
        assert!(at(&far[0]).z > 0.0 && at(&far[0]).x > at(&far[1]).x);
        assert!(at(&near[0]).z < 0.0 && at(&near[0]).x < at(&near[1]).x);
    }
}
