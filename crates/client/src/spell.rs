//! The player's bowling: who bowls, where the ball is meant to land, how it is
//! held, and how far they have got with it.

use glam::Vec2;

use game::bot::Bot;
use game::delivery::{
    ATTACK, Action, Bowler, Delivery, Grip, LATEST, Length, Release, Style, aims,
};
use game::difficulty::Difficulty;
use game::innings::Innings;
use game::shift::Shift;
use game::stance::Hand;

/// The bowlers to choose from, in the order of `ATTACK`: a word for the page
/// and for what is saved, and the name shown.
pub const BOWLERS: [(&str, &str); 5] = [
    ("quick", "Fast"),
    ("swing", "Swing"),
    ("seam", "Seam"),
    ("off-spin", "Off spin"),
    ("leg-spin", "Leg spin"),
];

/// What each does with the ball, in a few words.
pub const ABOUT: [&str; 5] = [
    "Pace and bounce",
    "Bends in the air",
    "Moves off the pitch",
    "Steady turn",
    "The most turn",
];

/// The order they are shown in: the quicks, then the spinners.
pub const SHOWN: [usize; 5] = [0, 1, 2, 4, 3];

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
    /// Before an over, since then: the player picks who bowls it.
    Choosing {
        since: f64,
    },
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
    /// The field, and the hand it is set to.
    shift: Option<(Hand, Shift)>,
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
            shift: None,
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

    /// Has `style` bowl on with `action`, to a batter who starts afresh.
    pub fn take_over(&mut self, style: &'static Style, action: Action, seed: u64) {
        let same = |s: &Style| s.name == style.name;
        self.change(ATTACK.iter().position(same).unwrap_or(0));
        self.action = action;
        self.bot = Bot::new(seed);
        self.shift = None;
    }

    /// Aims at `spot`, or as near it as the bowler may.
    pub fn move_to(&mut self, spot: Vec2) {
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
        if let Some((_, shift)) = &mut self.shift {
            shift.tick(dt);
        }
    }

    /// Sets the field for the next ball of `innings`: there at once for a new
    /// over, or a batter of the other hand, and jogging across within one.
    pub fn next_field(&mut self, innings: &Innings) {
        let hand = innings.hand();
        if innings.new_over() || self.shift.as_ref().is_none_or(|(h, _)| *h != hand) {
            let field = innings.field_for(self.grip(), self.action);
            self.shift = Some((hand, Shift::there(field, innings.most_out())));
        } else {
            self.shift_field(innings);
        }
    }

    /// Sends the field to where it should be for the ball as it is held.
    pub fn shift_field(&mut self, innings: &Innings) {
        let field = innings.field_for(self.grip(), self.action);
        if let Some((_, shift)) = &mut self.shift {
            shift.send(field);
        }
    }

    /// Comes in to bowl in `secs`: whoever can't be there by then stops.
    pub fn come_in(&mut self, secs: f32) {
        self.stage = Stage::RunUp;
        if let Some((_, shift)) = &mut self.shift {
            shift.settle(secs);
        }
    }

    /// Has the fielders of `d` stand where they are now.
    pub fn stand(&self, d: &mut Delivery) {
        if let Some((hand, shift)) = &self.shift {
            d.field = shift.field(*hand);
        }
    }

    /// The ball let go `late` in `innings`, at `level`.
    pub fn bowl(
        &mut self,
        innings: &mut Innings,
        level: Difficulty,
        late: Option<f32>,
    ) -> Delivery {
        if let Some((_, shift)) = &mut self.shift {
            shift.arrive();
        }
        self.release(innings, level, late)
    }

    fn release(&self, innings: &mut Innings, level: Difficulty, late: Option<f32>) -> Delivery {
        let release = Release {
            spot: self.spot,
            grip: self.grip(),
            action: self.action,
            late,
        };
        let mut d = innings.release(release, level.release_window());
        self.stand(&mut d);
        d
    }

    /// The ball to run in with until it is let go.
    pub fn stand_in(&self, innings: &Innings, level: Difficulty) -> Delivery {
        let mut d = self.release(&mut innings.clone(), level, Some(0.0));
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
}

/// Where a ball meant for `spot` lands, in words, to a `hand`ed batter.
pub fn spot_words(kind: Bowler, hand: Hand, spot: Vec2) -> String {
    let off = -spot.x * hand.side();
    let line = match off {
        o if o > 0.3 => "outside off",
        o if o > 0.06 => "off stump",
        o if o >= -0.06 => "middle stump",
        o if o >= -0.2 => "leg stump",
        _ => "down the leg side",
    };
    format!("{}, {line}", Length::of(kind, spot.y).name())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_is_named_for_the_batter_it_is_bowled_to() {
        let words = |hand, x, z| spot_words(Bowler::Pace, hand, Vec2::new(x, z));
        assert_eq!(words(Hand::Right, -0.2, 5.0), "Good length, off stump");
        assert_eq!(words(Hand::Left, -0.2, 5.0), "Good length, leg stump");
        assert_eq!(words(Hand::Right, 0.0, 1.0), "Yorker, middle stump");
        assert_eq!(words(Hand::Left, 0.7, 10.5), "Bouncer, outside off");
        assert_eq!(words(Hand::Right, 0.7, 8.0), "Short, down the leg side");
    }
}
