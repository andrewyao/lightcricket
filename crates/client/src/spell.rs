//! The player's bowling: who bowls, where the ball is meant to land, how it is
//! held, and how far they have got with it.

use glam::Vec2;

use game::ball::Flight;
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

/// Which side of the stumps the bowler comes in from, as they and those who
/// keep clear of them walk across from one to the other.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Across {
    /// Where they are, -1 to 1, as `Action::lane` has it, and how fast they go.
    pub at: f32,
    pub going: f32,
    /// How far they have gone in all.
    pub gone: f32,
}

/// How fast they walk across, and how hard they set off and pull up.
const WALK: f32 = 1.45;
const GETS_GOING: f32 = 4.0;

impl Across {
    /// On the side of `lane` already.
    pub fn there(lane: f32) -> Across {
        Across {
            at: lane,
            going: 0.0,
            gone: 0.0,
        }
    }

    pub fn is_there(&self, lane: f32) -> bool {
        self.at == lane && self.going == 0.0
    }

    /// Walks on toward `lane` for `dt` seconds.
    fn tick(&mut self, lane: f32, mut dt: f32) {
        const STEP: f32 = 1.0 / 120.0;
        while dt > 0.0 && !self.is_there(lane) {
            let step = dt.min(STEP);
            dt -= STEP;
            let far = lane - self.at;
            let wants = far.signum() * WALK.min((2.0 * GETS_GOING * far.abs()).sqrt());
            let most = GETS_GOING * step;
            self.going += (wants - self.going).clamp(-most, most);
            let by = self.going * step;
            self.gone += by.abs();
            self.at += by;
            if (lane - self.at).abs() < 0.01 && self.going.abs() < 0.4 {
                *self = Across {
                    gone: self.gone,
                    ..Across::there(lane)
                };
            }
        }
    }
}

/// Seconds the binoculars take to go up to the eyes, or down.
const RAISES: f32 = 0.5;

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
    /// The side they all stand on for it.
    pub across: Across,
    /// How far down the binoculars are that the pitch is looked at through from
    /// the mark: 0 at the eyes, to 1.
    lowered: f32,
    /// How much of a look they have at everyone walking across, to 1.
    looks_round: f32,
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
            across: Across::there(Action::default().lane()),
            lowered: 0.0,
            looks_round: 0.0,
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
        self.stand_across();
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

    /// Has everyone on the side they bowl from at once.
    pub fn stand_across(&mut self) {
        self.across = Across::there(self.action.lane());
    }

    /// Whether they are still walking over to that.
    pub fn crossing(&self) -> bool {
        !self.across.is_there(self.action.lane())
    }

    /// Seconds until they are there.
    pub fn crosses_in(&self) -> f32 {
        const STEP: f32 = 1.0 / 60.0;
        let (mut then, mut secs) = (self.across, 0.0);
        while !then.is_there(self.action.lane()) {
            then.tick(self.action.lane(), STEP);
            secs += STEP;
        }
        secs
    }

    /// Waits at the mark, with the binoculars still to be raised.
    pub fn take_mark(&mut self) {
        self.stage = Stage::Mark;
        self.lowered = 1.0;
    }

    /// How far the binoculars are up, 0 to 1.
    pub fn raised(&self) -> f32 {
        1.0 - crate::camera::smooth(self.lowered)
    }

    /// How much wider the view is for everyone to be seen walking across, 0 to
    /// 1.
    pub fn widened(&self) -> f32 {
        crate::camera::smooth(self.looks_round)
    }

    pub fn tick(&mut self, dt: f32) {
        // Down for a look at everyone as they walk across, then up again.
        if self.crossing() {
            self.lowered = (self.lowered + dt / RAISES).min(1.0);
            self.looks_round = (self.looks_round + dt / RAISES).min(1.0);
        } else if self.stage == Stage::Mark {
            self.lowered = (self.lowered - dt / RAISES).max(0.0);
        }
        if !self.crossing() {
            self.looks_round = (self.looks_round - dt / RAISES).max(0.0);
        }
        self.across.tick(self.action.lane(), dt);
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

    /// How the ball is meant to go, aimed where the mark is, to a `hand`ed
    /// batter; and how it would if it came straight on off the pitch.
    pub fn meant(&self, hand: Hand) -> [Flight; 2] {
        let release = Release {
            spot: self.mark,
            grip: self.grip(),
            action: self.action,
            late: Some(0.0),
        };
        Delivery::meant(self.style(), &release, hand)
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

/// What a ball held with `grip` in `arm` does, in words, to a `hand`ed batter:
/// off the pitch, or through the air if it is all there.
pub fn does(grip: &Grip, arm: Hand, hand: Hand) -> String {
    let way = |to: f32| if to < 0.0 { "away from" } else { "in to" };
    let (least, most) = grip.kick;
    let bounce = match (least + most) / 2.0 {
        _ if most - least > 0.4 => Some("may jump up or stay low"),
        k if k > 1.1 => Some("bounces higher"),
        k if k < 0.9 => Some("stays low"),
        _ => None,
    };
    let mut says = Vec::new();
    if grip.swing.abs() >= 1.0 {
        says.push(format!("swings {} the batter in the air", way(grip.swing)));
    }
    if grip.turn.abs() >= 0.5 {
        let to = grip.turn * arm.side() * hand.side();
        says.push(format!("turns {} the batter after it bounces", way(to)));
    } else if grip.seam >= 0.4 {
        says.push("may dart either way after it bounces".to_owned());
    } else {
        says.push(match bounce {
            Some(bounce) => format!("goes straight on and {bounce}"),
            None => "goes straight on".to_owned(),
        });
    }
    if grip.pace < 0.9 {
        says.insert(0, "comes slower".to_owned());
    }
    let says = says.join(", then ");
    says[..1].to_uppercase() + &says[1..]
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
    fn everyone_walks_across_when_the_bowler_changes_sides() {
        let mut s = Spell::new(1);
        let from = s.across.at;
        s.action.around = true;
        assert_eq!(s.across.at, from, "no one jumps");
        let takes = s.crosses_in();
        assert!((1.0..2.5).contains(&takes), "{takes}");
        let mut was = s.across.at;
        for _ in 0..(takes * 60.0).ceil() as usize + 1 {
            s.tick(1.0 / 60.0);
            assert!((s.across.at - was).abs() < 1.1 * WALK / 60.0);
            was = s.across.at;
        }
        assert!(!s.crossing());
        assert_eq!(s.across.at, -from);
        // Changing their mind half way, they turn back from where they are.
        s.action.around = false;
        for _ in 0..40 {
            s.tick(1.0 / 60.0);
        }
        let half = s.across.at;
        s.action.around = true;
        s.tick(1.0 / 60.0);
        assert!((s.across.at - half).abs() < 0.05);
        assert!(s.crosses_in() < takes);
    }

    #[test]
    fn a_grip_goes_the_way_it_says() {
        for (style, name, [right, left]) in [
            (4, "Leg break", ["away from", "in to"]),
            (4, "Googly", ["in to", "away from"]),
            (3, "Off break", ["in to", "away from"]),
            (2, "Leg cutter", ["away from", "in to"]),
        ] {
            for (hand, way) in [(Hand::Right, right), (Hand::Left, left)] {
                let mut s = Spell::new(1);
                s.change(style);
                s.hold(s.style().grips.iter().position(|g| g.name == name).unwrap());
                let says = does(s.grip(), Hand::Right, hand);
                let want = format!("Turns {way} the batter after it bounces");
                assert_eq!(says, want, "{name}");
                // And so it is drawn: away from them is to their off side.
                let [goes, straight] = s.meant(hand);
                let at = |f: &Flight| f.at(f.crossing(0.0, 0.0).unwrap()).x;
                let off = (at(&straight) - at(&goes)) * hand.side();
                assert_eq!(off > 0.05, way == "away from", "{name}: {off}");
                // From the other arm it turns the other way.
                assert_ne!(does(s.grip(), Hand::Left, hand), says);
            }
        }
        let first = |k: usize, grip: usize| does(&ATTACK[k].grips[grip], Hand::Right, Hand::Right);
        assert_eq!(
            first(1, 0),
            "Swings away from the batter in the air, then goes straight on"
        );
        assert_eq!(first(4, 3), "Goes straight on and stays low");
    }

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
