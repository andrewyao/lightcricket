//! The scoreboard: the words on the white sight screens, how they are laid
//! out, and whether the player can read them there or needs the corner panel.

use std::f32::consts::PI;

use glam::Vec3;
use lightrender::{Instance, Shape, View};

use art::{letters, surface};
use game::ground::MID;
use game::innings::{Innings, Status};
use game::play::Outcome;

use crate::session::{Phase, Players, Session};

/// The screens stand this far from the middle of the ground, one behind each
/// end, and are this big.
pub const AWAY: f32 = 71.0;
pub const SIZE: Vec3 = Vec3::new(26.0, 12.4, 0.6);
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
    pub bowler: String,
    /// What came of each ball of this over.
    pub balls: Vec<String>,
}

impl Words {
    /// Who is playing, and nothing else.
    fn teams(s: &Session) -> Words {
        Words {
            score: format!("{} V {}", s.sides.batting.code(), s.sides.fielding.code()),
            ..Words::default()
        }
    }

    pub fn of(s: &Session, now: f64) -> Words {
        let (batting, fielding) = (s.sides.batting, s.sides.fielding);
        if matches!(
            s.phase,
            Phase::Menu | Phase::Calibrate { .. } | Phase::Practice { .. }
        ) {
            return Words {
                need: "LIGHT CRICKET".to_owned(),
                ..Words::teams(s)
            };
        }
        let i = s.scoreboard(now);
        let need = match i.status() {
            Status::Batting => need(i),
            Status::Won => format!("{} WIN", batting.name()),
            Status::Closed => "INNINGS OVER".to_owned(),
            Status::Lost => match (s.players, i.needed()) {
                (Players::Two, Some(1)) => "MATCH TIED".to_owned(),
                (Players::Two, _) => format!("{} WIN", fielding.name()),
                (Players::One, Some(1)) => "1 RUN SHORT".to_owned(),
                (Players::One, n) => format!("{} RUNS SHORT", n.unwrap_or(0)),
            },
        };
        let target = match i.status() {
            Status::Closed => Some(i.runs + 1),
            _ => i.target,
        };
        Words {
            score: format!("{} {}", batting.code(), score(i)),
            overs: overs(i).to_uppercase(),
            target: target.map_or_else(String::new, |t| format!("TARGET {t}")),
            need: need.to_uppercase(),
            bowler: s.delivery.style.name.to_uppercase(),
            balls: s.this_over(now).iter().map(|&o| ball(o)).collect(),
        }
    }
}

pub fn score(i: &Innings) -> String {
    format!("{}/{}", i.runs, i.wickets)
}

pub fn overs(i: &Innings) -> String {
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

fn ball(o: Outcome) -> String {
    match o {
        Outcome::Out(_) => "W".to_owned(),
        o => o.runs().to_string(),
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
const BIG: f32 = 2.4;
const MIDDLE: f32 = 1.5;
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
        Line::centred(&w.need, 8.4, MIDDLE),
        Line::left(&w.bowler, -edge, WORDS_FROM + SMALL / 2.0, SMALL),
    ];
    // Each ball in its own place, so that the over fills up from the left.
    let step = 1.5;
    for (k, ball) in w.balls.iter().enumerate() {
        let x = edge - (6 - k) as f32 * step + step / 2.0;
        let x = x - Line::width(ball) * SMALL / 2.0;
        out.push(Line::left(ball, x, WORDS_FROM + SMALL / 2.0, SMALL));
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

/// How thick a letter's tile is: too thin for its edges to show.
const TILE: f32 = 1e-5;

/// The letters on both screens at `now`: the scoreboard, or only the teams
/// if the corner panel has the score for the whole of this ball.
pub fn letters(s: &Session, now: f64, scored: bool) -> Vec<Instance> {
    let playing = matches!(s.phase, Phase::Ball | Phase::Replay { .. });
    let lines = lines(&if scored || !playing {
        Words::of(s, now)
    } else {
        Words::teams(s)
    });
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
                    let at = Vec3::new(-end * (x + wide / 2.0), line.y, z);
                    let size = Vec3::new(wide, line.size, TILE);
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

/// The fewest pixels a metre of the screen may take up for its small words
/// to be about the size of the corner panel's.
const PIXELS_PER_METRE: f32 = 8.5;
/// A window narrower or shorter than this is a phone's.
const PHONE: u32 = 600;

/// Whether the words behind the bowler can be read in `view`, in a window of
/// `size` CSS pixels, clear of its edges, the caption and the pause button.
pub fn readable(view: &View, size: [u32; 2]) -> bool {
    if size[0].min(size[1]) < PHONE {
        return false;
    }
    let edge = SIZE.x / 2.0 - MARGIN;
    let z = MID + AWAY - SIZE.z / 2.0;
    let corner = |x: f32, y: f32| view.project(Vec3::new(-x, y, z), size);
    let (Some([left, top]), Some([right, bottom])) =
        (corner(-edge, WORDS_TO), corner(edge, WORDS_FROM))
    else {
        return false;
    };
    let (wide, tall) = (size[0] as f32, size[1] as f32);
    let on = left > 0.0 && right < wide && top > 0.0 && bottom < tall;
    let clear = top > 80.0 || (left > 300.0 && right < wide - 80.0);
    on && clear && (right - left) / (2.0 * edge) >= PIXELS_PER_METRE
}

/// Where the player reads the score: off the board for as long as it can be
/// read, else off the corner panel. It changes from one to the other at most
/// once a ball, and never as the ball comes.
#[derive(Copy, Clone, Debug, Default)]
pub struct Place {
    /// The ball it was chosen for, by its release.
    ball: Option<f64>,
    /// Whether the board could be read as this ball began.
    pub scored: bool,
    pub on_board: bool,
}

impl Place {
    /// Chooses at `now`, when the board can be read or not as `readable`
    /// says.
    pub fn choose(&mut self, s: &Session, now: f64, readable: bool) {
        if s.phase != Phase::Ball {
            self.on_board = false;
        } else if self.ball != Some(s.release) {
            *self = Place {
                ball: Some(s.release),
                scored: readable,
                on_board: readable,
            };
        } else if s.ball_met(now) {
            self.on_board &= readable;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{self, Eyes, Focus};
    use crate::nation::{Nation, Sides};
    use crate::people;
    use crate::session::Input;
    use game::delivery::Bowler;
    use game::difficulty::Difficulty;
    use game::shot::{self, Key};
    use game::stance::{Hand, Stance};

    fn game(players: Players, seed: u64) -> Session {
        let mut s = Session::new(seed);
        s.input(Input::Players(players), 0.0);
        s.input(Input::Nation(Nation::Australia), 0.0);
        s.input(Input::Go, 0.0);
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
            s.tick(*now);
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
            bowler: "OPENING QUICK".to_owned(),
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
            s.input(Input::Go, now);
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
                assert_eq!(said[whole].bowler, "OPENING QUICK");
                assert_eq!(said[whole + 1].bowler, "OFF-SPINNER");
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
        s.input(Input::Go, now);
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
                    bowler: "OPENING QUICK".to_owned(),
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
                        for k in 0..=80 {
                            let p = people::ball_in_hand(kind, -0.05 * k as f32);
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

    #[test]
    fn it_is_read_on_a_tv_or_a_desk_but_not_a_phone_or_looking_down() {
        let stance = Stance::default();
        let up = Eyes::new();
        let mut down = Eyes::new();
        for _ in 0..60 {
            down.follow(stance.eyes(), Vec3::new(0.0, 0.0, 3.0), Focus::Bowler, 0.05);
        }
        let aspect = |[w, h]: [u32; 2]| w as f32 / h as f32;
        for size in [[1920, 1080], [3840, 2160], [1440, 789], [1280, 800]] {
            let eyes = up.view(&stance, Vec3::ZERO, aspect(size));
            assert!(readable(&eyes, size), "{size:?}");
            let looks = down.view(&stance, Vec3::ZERO, aspect(size));
            assert!(!readable(&looks, size), "{size:?}");
        }
        for size in [[390, 844], [440, 956], [844, 390], [1280, 500]] {
            let eyes = up.view(&stance, Vec3::ZERO, aspect(size));
            assert!(!readable(&eyes, size), "{size:?}");
        }
        let tv = [1920, 1080];
        let mut behind = Eyes::new();
        behind.follow_from_behind(Vec3::Z, Focus::Delivery, 0.1);
        assert!(readable(&behind.view_from_behind(aspect(tv)), tv));
    }

    #[test]
    fn the_score_moves_at_most_once_a_ball_and_not_as_it_comes() {
        let mut s = game(Players::One, 4);
        let start = s.release - 1.0;
        let mut place = Place::default();
        let mut on_board = |s: &Session, now: f64, readable: bool| {
            place.choose(s, now, readable);
            place.on_board
        };
        assert!(on_board(&s, start, true));
        // Looking down at the ball coming in.
        assert!(on_board(&s, s.release + 0.4, false));
        s.tick(s.release + 0.3);
        s.tick(s.release + 1.5);
        let dead = s.release + f64::from(s.played.as_ref().unwrap().dead);
        assert!(on_board(&s, dead, true));
        assert!(!on_board(&s, dead + 0.1, false));
        assert!(!on_board(&s, dead + 0.2, true));
        // The next ball starts afresh, and stays with the panel if it must.
        s.tick(dead + 9.0);
        assert_eq!(s.phase, Phase::Ball);
        assert!(!on_board(&s, dead + 9.0, false));
        assert!(!on_board(&s, dead + 9.1, true));
    }

    #[test]
    fn both_screens_read_the_right_way_round() {
        let mut s = game(Players::One, 4);
        s.sides = Sides::drawn(Nation::Australia, 0);
        s.difficulty = Difficulty::Easy;
        let all = letters(&s, 0.0, true);
        let (far, near) = all.split_at(all.len() / 2);
        let at = |i: &Instance| i.model.transform_point3(Vec3::ZERO);
        // Looking down the pitch +X is to the left; looking back, the right.
        assert!(at(&far[0]).z > 0.0 && at(&far[0]).x > at(&far[1]).x);
        assert!(at(&near[0]).z < 0.0 && at(&near[0]).x < at(&near[1]).x);
    }
}
