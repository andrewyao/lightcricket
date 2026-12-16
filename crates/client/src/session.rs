//! The game from the player's side: the menu, each ball from run-up to
//! replay, and the result. It holds no clock of its own: every call says
//! what time it is, in seconds.

use game::delivery::Delivery;
use game::difficulty::Difficulty;
use game::innings::{Format, Innings, Status};
use game::play::{Outcome, Played};
use game::shot::{self, Contact, Key, Shot, Stroke};
use game::stance::{Hand, Stance};
use game::umpire::Dismissal;

use crate::camera::{self, Cut, Eyes};
use crate::nation::{Nation, Sides};
use crate::people::run_up;

/// What the player did.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Input {
    Shot {
        key: Key,
        soft: bool,
    },
    /// Arrow keys: across (+ to the screen left), and down the pitch.
    Nudge(i32, i32),
    /// Space or Enter: start, skip the replay, carry on.
    Go,
    /// Quit to the menu.
    Back,
    Difficulty(Difficulty),
    Hand(Hand),
    /// The side you bat for.
    Nation(Nation),
    /// How many overs the next game lasts.
    Overs(u8),
    /// Whether the batters run between the wickets next game.
    Running(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Menu,
    /// A ball, from the pause before the run-up until it is dead.
    Ball,
    Replay {
        start: f64,
        cuts: Vec<Cut>,
    },
    Over,
}

/// Something to hear.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Sound {
    /// Bat on ball: 0 to 1, how sweetly.
    Bat(f32),
    Pads,
    Stumps,
    Crowd(f32),
}

/// When to press, as a slider: shown from the start of the run-up, a
/// marker runs down it through the middle at the moment that meets the
/// ball best.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Hint {
    /// 0 at the top to 1 at the bottom.
    pub marker: f32,
    /// The band around the centre line that the level forgives: how far
    /// above it (early) and below (late).
    pub early: f32,
    pub late: f32,
    /// Where the marker was at the press, and whether it was in the band.
    pub pressed: Option<(f32, bool)>,
}

/// Seconds the marker takes from the top of the slider to its centre line.
const LEAD_IN: f32 = 0.8;
/// Where the centre line, the moment to press, sits down the slider: low,
/// so the marker's run in is long and the late side short.
pub const CENTRE: f32 = 0.75;

/// A breath before the bowler sets off.
const PAUSE: f64 = 1.5;
/// How long the result shows before the replay.
const BANNER: f32 = 1.6;

#[derive(Clone, Debug)]
pub struct Session {
    pub difficulty: Difficulty,
    pub hand: Hand,
    pub format: Format,
    /// You bat; a rival drawn each game bowls.
    pub sides: Sides,
    pub innings: Innings,
    pub stance: Stance,
    pub delivery: Delivery,
    /// The clock when the ball leaves the hand.
    pub release: f64,
    pub shot: Option<Shot>,
    pub played: Option<Played>,
    pub phase: Phase,
    pub eyes: Eyes,
    seed: u64,
    heard: f32,
}

impl Session {
    pub fn new(seed: u64) -> Session {
        let difficulty = Difficulty::Easy;
        let hand = Hand::default();
        let format = Format {
            overs: 2,
            ..Format::default()
        };
        let mut innings = Innings::of(format, difficulty, hand, seed);
        let delivery = innings.bowl();
        Session {
            difficulty,
            hand,
            format,
            sides: Sides::drawn(Nation::default(), seed),
            innings,
            stance: Stance::new(hand),
            delivery,
            release: 0.0,
            shot: None,
            played: None,
            phase: Phase::Menu,
            eyes: Eyes::new(),
            seed,
            heard: f32::NEG_INFINITY,
        }
    }

    /// Seconds since the ball left the hand: negative in the run-up.
    pub fn ball_time(&self, now: f64) -> f32 {
        (now - self.release) as f32
    }

    fn start(&mut self, now: f64) {
        crate::usage::track("game_started");
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.innings = Innings::of(self.format, self.difficulty, self.hand, self.seed);
        self.next_ball(now);
    }

    fn next_ball(&mut self, now: f64) {
        if self.innings.status() != Status::Batting {
            self.phase = Phase::Over;
            return;
        }
        self.delivery = self.innings.bowl();
        let (_, run) = run_up(self.delivery.bowler);
        self.release = now + PAUSE + f64::from(run);
        self.stance = Stance::new(self.hand);
        self.shot = None;
        self.played = None;
        self.eyes = Eyes::new();
        self.heard = f32::NEG_INFINITY;
        self.phase = Phase::Ball;
    }

    pub fn input(&mut self, input: Input, now: f64) {
        let t = self.ball_time(now);
        match (&self.phase, input) {
            (_, Input::Back) => {
                self.sides = Sides::drawn(self.sides.batting, self.seed);
                self.phase = Phase::Menu;
            }
            (Phase::Menu, Input::Difficulty(d)) => self.difficulty = d,
            (Phase::Menu, Input::Hand(h)) => self.hand = h,
            (Phase::Menu, Input::Nation(n)) => self.sides = Sides::drawn(n, self.seed),
            (Phase::Menu | Phase::Over, Input::Overs(n)) if Format::OVERS.contains(&n) => {
                self.format.overs = n;
            }
            (Phase::Menu | Phase::Over, Input::Running(on)) => self.format.running = on,
            (Phase::Menu | Phase::Over, Input::Go) => self.start(now),
            (Phase::Over, Input::Difficulty(d)) => self.difficulty = d,
            (Phase::Replay { .. }, Input::Go) => self.next_ball(now),
            (Phase::Ball, Input::Nudge(x, z)) if self.played.is_none() => self.stance.nudge(x, z),
            (Phase::Ball, Input::Shot { key, soft }) if self.played.is_none() && t > -0.3 => {
                let shot = Shot {
                    key,
                    soft,
                    pressed: t,
                };
                self.shot = Some(shot);
                self.played = Some(self.innings.play(&self.delivery, self.stance, Some(shot)));
            }
            _ => {}
        }
    }

    /// Moves the game on to `now`, and says what was heard since.
    pub fn tick(&mut self, now: f64) -> Vec<Sound> {
        let t = self.ball_time(now);
        match &self.phase {
            Phase::Ball => {
                if self.played.is_none() && t > self.unplayed_by() {
                    self.played = Some(self.innings.play(&self.delivery, self.stance, None));
                }
                let sounds = self.sounds(t);
                self.heard = t;
                // The result shows, then a replay of the big moments, then
                // the next ball.
                if let Some(p) = self.played.as_ref().filter(|p| t > p.dead + BANNER) {
                    if worth_a_replay(p.outcome) {
                        self.phase = Phase::Replay {
                            start: now,
                            cuts: camera::cuts(p),
                        };
                    } else {
                        self.next_ball(now);
                    }
                }
                sounds
            }
            Phase::Replay { start, cuts } => {
                if camera::at(cuts, (now - start) as f32).is_none() {
                    self.next_ball(now);
                }
                Vec::new()
            }
            Phase::Menu | Phase::Over => Vec::new(),
        }
    }

    /// When a ball not played at has gone past the bat.
    fn unplayed_by(&self) -> f32 {
        self.delivery
            .flight
            .crossing(-0.3, 0.0)
            .unwrap_or(self.delivery.flight.end())
    }

    fn sounds(&self, t: f32) -> Vec<Sound> {
        let Some(p) = &self.played else {
            return Vec::new();
        };
        let now = |at: Option<f32>| at.is_some_and(|a| a > self.heard && a <= t);
        let mut out = Vec::new();
        if now(p.bat) {
            let sweet = match p.stroked.and_then(|s| s.hit).map(|h| h.contact) {
                Some(Contact::Middled { quality }) => quality,
                Some(Contact::Edged { .. }) => 0.15,
                _ => 0.35,
            };
            out.push(Sound::Bat(sweet));
        }
        if now(p.pads) {
            out.push(Sound::Pads);
        }
        if now(p.stumps) {
            out.push(Sound::Stumps);
        }
        if now(Some(p.dead - 0.4)) {
            match p.outcome {
                Outcome::Six => out.push(Sound::Crowd(1.0)),
                Outcome::Four => out.push(Sound::Crowd(0.7)),
                Outcome::Out(_) => out.push(Sound::Crowd(0.8)),
                _ => {}
            }
        }
        out
    }

    /// The headline for the ball, once it is dead.
    pub fn banner(&self, now: f64) -> Option<String> {
        let p = self.played.as_ref()?;
        if self.ball_time(now) < p.dead && !matches!(self.phase, Phase::Replay { .. }) {
            return None;
        }
        Some(match p.outcome {
            Outcome::Six => "SIX!".to_owned(),
            Outcome::Four => "FOUR!".to_owned(),
            Outcome::Dot => "Dot ball".to_owned(),
            Outcome::Runs(1) => "1 run".to_owned(),
            Outcome::Runs(n) => format!("{n} runs"),
            Outcome::Out(Dismissal::Caught { by }) => {
                let field = self.delivery.field;
                let name = field[by].name;
                if field[by].keeper() {
                    "OUT! Caught behind".to_owned()
                } else {
                    format!("OUT! Caught at {name}")
                }
            }
            Outcome::Out(d) => format!("OUT! {}", d.name()),
        })
    }

    /// How the stroke measured up, once the bat has come down.
    pub fn verdict(&self, now: f64) -> Option<String> {
        let p = self.played.as_ref()?;
        let s = p.stroked?;
        if self.ball_time(now) < s.timing.swing.min(p.dead)
            && !matches!(self.phase, Phase::Replay { .. })
        {
            return None;
        }
        let tolerance = self.difficulty.tolerance();
        let ms = (s.timing.error * 1000.0).round();
        let when = if s.perfect {
            "Perfect hit".to_owned()
        } else if !ms.is_finite() {
            "Nowhere near it".to_owned()
        } else if ms == 0.0 {
            "On time".to_owned()
        } else if ms < 0.0 {
            format!("Early by {} ms", -ms)
        } else {
            format!("Late by {ms} ms")
        };
        let room = if !s.perfect
            && s.timing.error.abs() <= tolerance.window
            && ms.is_finite()
            && ms != 0.0
        {
            " (within the window)"
        } else {
            ""
        };
        let middle = if s.timing.miss.is_finite() && s.timing.miss > tolerance.reach {
            format!(
                " · missed the middle by {:.0} cm",
                (s.timing.miss - tolerance.reach) * 100.0
            )
        } else {
            String::new()
        };
        let contact = match s.hit.map(|h| h.contact) {
            Some(Contact::Middled { quality }) => format!("Middled {:.0}%", quality * 100.0),
            Some(Contact::Edged { outside: true }) => "Outside edge".to_owned(),
            Some(Contact::Edged { outside: false }) => "Inside edge".to_owned(),
            None => "Beaten".to_owned(),
        };
        let soft = if s.soft { "soft " } else { "" };
        Some(format!(
            "{soft}{} — {contact} · {when}{room}{middle}",
            s.stroke.name()
        ))
    }

    /// What is coming down.
    pub fn about(&self, now: f64) -> Option<String> {
        if self.ball_time(now) < 0.0 {
            return None;
        }
        let d = &self.delivery;
        Some(format!("{} · {:.0} km/h", d.length.name(), d.kmh))
    }

    /// The timing slider, for the whole of a ball.
    pub fn hint(&self, now: f64) -> Option<Hint> {
        if self.phase != Phase::Ball {
            return None;
        }
        let (ideal, stroke) = shot::ideal(&self.delivery.flight, &self.stance)?;
        // The top `LEAD_IN` before the ideal moment, the centre line on it.
        let scale = CENTRE / LEAD_IN;
        let at = |s: f32| (CENTRE + (s - ideal) * scale).clamp(0.0, 1.0);
        let early = self.difficulty.tolerance().window;
        let late = shot::late_window(early, stroke);
        Some(Hint {
            marker: at(self.ball_time(now)),
            early: early * scale,
            late: late * scale,
            pressed: self.shot.map(|s| {
                let off = s.pressed - ideal;
                (at(s.pressed), -early <= off && off <= late)
            }),
        })
    }

    /// The shot played, and the stroke it became.
    pub fn stroke(&self) -> Option<(Shot, Stroke)> {
        let stroke = self.played.as_ref()?.stroked?.stroke;
        Some((self.shot?, stroke))
    }
}

/// Boundaries and wickets: caught, LBW, bowled.
fn worth_a_replay(outcome: Outcome) -> bool {
    matches!(outcome, Outcome::Four | Outcome::Six | Outcome::Out(_))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_left_alone_runs_from_run_up_to_the_next_ball() {
        let mut s = Session::new(3);
        s.input(Input::Go, 0.0);
        assert_eq!(s.phase, Phase::Ball);
        let first = s.delivery.clone();
        let mut now = 0.0;
        while s.phase != Phase::Over && (s.phase != Phase::Ball || s.delivery == first) {
            now += 1.0 / 60.0;
            s.tick(now);
            assert!(now < 30.0, "the ball ends");
        }
        assert!(s.phase == Phase::Ball || s.phase == Phase::Over);
        assert!(s.delivery != first || s.phase == Phase::Over);
        assert_eq!(s.innings.balls, 1);
    }

    #[test]
    fn wickets_and_boundaries_are_replayed_and_the_rest_are_not() {
        let (mut replayed, mut not) = (0, 0);
        for seed in 0..60 {
            let mut s = Session::new(seed);
            s.input(Input::Go, 0.0);
            let first = s.delivery.clone();
            let mut now = 0.0;
            while s.phase == Phase::Ball && s.delivery == first {
                now += 1.0 / 60.0;
                s.tick(now);
            }
            let outcome = s.played.as_ref().map(|p| p.outcome);
            let Phase::Replay { start, cuts } = s.phase.clone() else {
                assert!(!outcome.is_some_and(worth_a_replay), "seed {seed}");
                not += 1;
                continue;
            };
            assert!(outcome.is_some_and(worth_a_replay), "seed {seed}");
            replayed += 1;
            assert_eq!(s.banner(now), s.banner(start), "the banner stays up");
            let end = start + f64::from(camera::length(&cuts));
            s.tick(end - 0.01);
            assert!(matches!(s.phase, Phase::Replay { .. }));
            s.tick(end + 0.01);
            assert!(matches!(s.phase, Phase::Ball | Phase::Over), "seed {seed}");
        }
        assert!(replayed > 0 && not > 0, "{replayed} replayed, {not} not");
    }

    #[test]
    fn go_skips_the_replay() {
        let mut s = Session::new(0);
        s.input(Input::Go, 0.0);
        s.played = Some(s.innings.play(&s.delivery, s.stance, None));
        s.phase = Phase::Replay {
            start: 10.0,
            cuts: camera::cuts(s.played.as_ref().unwrap()),
        };
        s.input(Input::Go, 10.5);
        assert!(matches!(s.phase, Phase::Ball | Phase::Over));
    }

    #[test]
    fn a_shot_is_played_once_and_only_after_the_run_up() {
        let mut s = Session::new(5);
        s.input(Input::Go, 0.0);
        let release = s.release;
        s.input(
            Input::Shot {
                key: Key::Right,
                soft: false,
            },
            release - 1.0,
        );
        assert!(
            s.played.is_none(),
            "too soon: the bowler is still running in"
        );
        s.input(
            Input::Shot {
                key: Key::Right,
                soft: false,
            },
            release + 0.3,
        );
        let first = s.shot;
        s.input(
            Input::Shot {
                key: Key::Left,
                soft: false,
            },
            release + 0.35,
        );
        assert_eq!(s.shot, first);
        assert_eq!(s.innings.balls, 1);
    }

    #[test]
    fn the_rival_in_the_menu_is_the_one_you_play() {
        for seed in 0..20 {
            let mut s = Session::new(seed);
            s.input(Input::Nation(Nation::WestIndies), 0.0);
            let shown = s.sides;
            s.input(Input::Go, 0.0);
            assert_eq!(s.sides, shown, "seed {seed}");
        }
    }

    #[test]
    fn pressing_as_the_hint_crosses_the_middle_meets_the_ball() {
        for seed in 0..12 {
            let mut s = Session::new(seed);
            s.difficulty = Difficulty::Easy;
            s.input(Input::Go, 0.0);
            let release = s.release;
            let Some((ideal, stroke)) = shot::ideal(&s.delivery.flight, &s.stance) else {
                continue;
            };
            let now = release + f64::from(ideal);
            let hint = s.hint(now).expect("a hint while the ball comes");
            assert!(
                (hint.marker - CENTRE).abs() < 1e-3,
                "the centre line: {hint:?}"
            );
            assert!(s.hint(release + 0.01).unwrap().marker < hint.marker);
            assert_eq!(
                s.hint(release - 2.0).unwrap().marker,
                0.0,
                "waiting at the top in the run-up"
            );
            let key = if stroke.spec().yaw * s.stance.hand.side() > 0.0 {
                Key::Left
            } else {
                Key::Right
            };
            s.input(Input::Shot { key, soft: false }, now);
            assert_eq!(s.hint(now).unwrap().pressed, Some((hint.marker, true)));
            let hit = s
                .played
                .as_ref()
                .and_then(|p| p.stroked)
                .and_then(|t| t.hit);
            // A wide one wants the stance moved, not better timing.
            if s.delivery.line == game::delivery::Line::WideOff {
                continue;
            }
            assert!(
                hit.is_some(),
                "seed {seed}: {:?} {:?} {:?} {:?}",
                s.delivery.length,
                s.delivery.line,
                s.played.as_ref().map(|p| p.outcome),
                s.played.as_ref().and_then(|p| p.stroked).map(|t| t.timing)
            );
        }
    }
}
