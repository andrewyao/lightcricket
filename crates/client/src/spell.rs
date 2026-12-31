//! The player's bowling: who bowls, where the ball is meant to land, how it is
//! held, and how far they have got with it.

use glam::Vec2;

use game::bot::Bot;
use game::delivery::{ATTACK, Action, Delivery, Grip, LATEST, Release, Style, aims};
use game::difficulty::Difficulty;
use game::innings::Innings;
use game::stance::Hand;

/// The bowlers to choose from, in the order of `ATTACK`: a word for the page
/// and for what is saved, and the name shown.
pub const BOWLERS: [(&str, &str); 5] = [
    ("quick", "Quick"),
    ("swing", "Swing"),
    ("seam", "Seam"),
    ("off-spin", "Off spin"),
    ("leg-spin", "Leg spin"),
];

/// Seconds before the ball is away that is the moment to let go: as the arm
/// starts over. The latest press is still before it.
pub const GREEN: f32 = 0.2;
/// A press sooner than this before the green is not one to let go.
const SOONEST: f32 = 0.6;
/// How far one press of an arrow moves the spot, across and along, in metres.
const STEP: Vec2 = Vec2::new(0.1, 0.5);
/// How fast the mark on the pitch goes to where it is sent.
const RATE: f32 = 22.0;

/// How far the bowler has got with a ball.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Stage {
    /// Waiting at the end of the run-up, to be told to come in.
    Mark,
    RunUp,
    /// Let go this many seconds after the green, or not at all.
    LetGo(Option<f32>),
}

#[derive(Clone, Debug)]
pub struct Spell {
    /// Which of `BOWLERS`.
    pub bowler: usize,
    pub action: Action,
    /// Where the ball is meant to land, (x, z), and where the mark for it is.
    pub spot: Vec2,
    pub mark: Vec2,
    /// How each bowler last held it.
    grips: [usize; 5],
    pub stage: Stage,
    pub bot: Bot,
}

impl Spell {
    pub fn new(seed: u64) -> Spell {
        let spot = Vec2::new(-0.2, 5.0);
        Spell {
            bowler: 0,
            action: Action::default(),
            spot,
            mark: spot,
            grips: [0; 5],
            stage: Stage::Mark,
            bot: Bot::new(seed),
        }
    }

    pub fn style(&self) -> &'static Style {
        &ATTACK[self.bowler]
    }

    /// Which of the bowler's grips it is held with.
    pub fn held(&self) -> usize {
        self.grips[self.bowler]
    }

    pub fn grip(&self) -> &'static Grip {
        &self.style().grips[self.held()]
    }

    /// Holds it the `k`th way, if the bowler has one.
    pub fn hold(&mut self, k: usize) {
        if k < self.style().grips.len() {
            self.grips[self.bowler] = k;
        }
    }

    /// Gives the ball to the `k`th bowler, whose balls the batter has not seen.
    pub fn change(&mut self, k: usize) {
        if k < BOWLERS.len() && k != self.bowler {
            self.bowler = k;
            self.bot.forget();
            self.move_to(self.spot);
        }
    }

    fn move_to(&mut self, spot: Vec2) {
        let (across, [full, short]) = aims(self.style().kind);
        let least = Vec2::new(-across, full);
        self.spot = spot.clamp(least, Vec2::new(across, short));
    }

    /// Moves the spot by presses of the arrows, as the bowler sees it: right,
    /// and up the pitch to the batter.
    pub fn aim(&mut self, right: i32, up: i32) {
        self.move_to(self.spot + STEP * Vec2::new(right as f32, -up as f32));
    }

    /// Whether the mark is still most of a press from the spot.
    pub fn moving(&self) -> bool {
        ((self.spot - self.mark) / STEP).abs().max_element() > 0.3
    }

    pub fn tick(&mut self, dt: f32) {
        self.mark += (self.spot - self.mark) * (1.0 - (-RATE * dt).exp());
    }

    /// The ball let go `late` in `innings`, at `level`.
    pub fn bowl(&self, innings: &mut Innings, level: Difficulty, late: Option<f32>) -> Delivery {
        let release = Release {
            spot: self.spot,
            grip: self.grip(),
            action: self.action,
            late,
        };
        let mut d = innings.release(release, level.release_window());
        // The field moves while the bowler waits, not as they run in.
        for f in &mut d.field {
            f.from = f.at;
        }
        d
    }

    /// The ball to run in with until it is let go.
    pub fn stand_in(&self, innings: &Innings, level: Difficulty) -> Delivery {
        let mut d = self.bowl(&mut innings.clone(), level, Some(0.0));
        d.ball.pos.z += d.overstep;
        d.overstep = 0.0;
        d
    }

    /// How late a press at `t`, from the ball being away, lets it go, if it is
    /// one to.
    pub fn press(t: f32) -> Option<f32> {
        let late = t + GREEN;
        (-SOONEST..=LATEST).contains(&late).then_some(late)
    }

    /// Whether at `t` it is too late to let go.
    pub fn ran_on(&self, t: f32) -> bool {
        self.stage == Stage::RunUp && t + GREEN > LATEST
    }

    /// The bowler, and the side they bowl from.
    pub fn words(&self) -> String {
        let arm = match self.action.arm {
            Hand::Right => "Right-arm",
            Hand::Left => "Left-arm",
        };
        let side = if self.action.around { "around" } else { "over" };
        let name = BOWLERS[self.bowler].1.to_lowercase();
        format!("{arm} {name}, {side} the wicket")
    }
}

/// How `late` a ball was let go, in words, where the level forgives `window`.
pub fn timing_words(late: Option<f32>, window: f32) -> &'static str {
    match late {
        None => "never let go",
        Some(l) if l > window => "too late: short",
        Some(l) if l < -window => "too early: full",
        Some(l) if l > window / 2.0 => "a little late",
        Some(l) if l < -window / 2.0 => "a little early",
        Some(_) => "on time",
    }
}
