//! A chase: so many runs to win, off so many balls, with so many wickets.

use crate::batter::{Build, Guard};
use crate::delivery::{ATTACK, Action, Bowler, Delivery, Grip, Release, Style};
use crate::difficulty::{Difficulty, Tolerance};
use crate::fielding::{self, Does, Fielder, Plan, Role, Scored};
use crate::play::{Extra, Outcome, Played, RunOut, play_with};
use crate::rand::Rng;
use crate::running;
use crate::scorecard::{self, Batted, Bowled};
use crate::shot::Shot;
use crate::stance::{Hand, Stance};
use crate::umpire::Dismissal;

pub const BALLS_PER_OVER: u8 = 6;

/// Sets the captain's chance apart from the bowler's, and the batting order's.
const FIELD: u64 = 0x9e37_79b9_7f4a_7c15;
const ORDER: u64 = 0xc2b2_ae3d_27d4_eb4f;

/// What kind of match: how long, and whether the batters run.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Format {
    /// Two, five or ten.
    pub overs: u8,
    /// Whether the batters run between the wickets. If not, only
    /// boundaries score.
    pub running: bool,
}

impl Format {
    pub const OVERS: [u8; 3] = [2, 5, 10];

    pub fn balls(self) -> u8 {
        self.overs * BALLS_PER_OVER
    }

    /// Wickets in hand: fewer in a shorter game.
    pub fn wickets(self) -> u8 {
        match self.overs {
            0..=2 => 3,
            3..=5 => 5,
            _ => 10,
        }
    }

    /// Who bowls each over, from `ATTACK`: in ten overs two each, in five
    /// one each, in two the opening quick and the off-spinner.
    fn plan(self) -> &'static [usize] {
        match self.overs {
            0..=2 => &[0, 3],
            3..=5 => &[0, 1, 2, 3, 4],
            _ => &[0, 1, 0, 2, 3, 4, 2, 3, 4, 1],
        }
    }

    /// The first overs, when only two fielders may be out.
    fn powerplay(self) -> u8 {
        if self.overs >= 10 { 2 } else { 1 }
    }

    /// The last overs, when the bowlers go for yorkers and slower balls.
    fn death(self) -> u8 {
        self.overs - if self.overs >= 10 { 2 } else { 1 }
    }
}

impl Default for Format {
    fn default() -> Format {
        Format {
            overs: 10,
            running: true,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Batting,
    Won,
    Lost,
    /// A side setting a target has run out of balls or wickets.
    Closed,
}

/// A ball in the scorebook.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Entry {
    pub outcome: Outcome,
    pub extra: Option<Extra>,
    /// Who bowled it.
    pub by: &'static Style,
    /// Where the fielder who caught it stood.
    pub catcher: Option<&'static str>,
    /// Who was run out off it.
    pub run_out: Option<RunOut>,
}

/// Who is in, by their places in the order. One past its end is nobody: the
/// side is out.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Crease {
    /// Who faces the next ball.
    pub facing: usize,
    pub other: usize,
}

/// The field as it stood for a ball.
#[derive(Copy, Clone, Debug)]
struct Field {
    over: u8,
    /// The hand it was set to.
    hand: Hand,
    plan: Plan,
    at: [Fielder; 11],
}

/// How much more the ball of a keen computer's bowler moves late, and how much
/// more readily it beats the bat.
const LATER: f32 = 1.35;
const BEATS: f32 = 1.6;

#[derive(Clone, Debug)]
pub struct Innings {
    /// The level the batter plays at.
    pub difficulty: Difficulty,
    /// Whether the computer's side plays a little better, as in a final. What
    /// it asks of a player's own timing is the same.
    pub keen: bool,
    pub format: Format,
    /// Who bats, in the order they come in: one more than can be out.
    pub(crate) order: Vec<Guard>,
    /// What wins; `None` while setting the target for the other side.
    pub target: Option<u16>,
    pub runs: u16,
    pub wickets: u8,
    /// The balls that count: no-balls and wides do not.
    pub balls: u8,
    pub log: Vec<Entry>,
    /// Where each stroke off the bat went, oldest first: the field follows.
    pub wagon: Vec<Scored>,
    /// Who bowls this over, when a player chooses.
    pub(crate) chosen: Option<&'static Style>,
    /// The field for the last ball, its over, and the plan for that.
    last: Option<Field>,
    seed: u64,
    pub(crate) rng: Rng,
}

impl Innings {
    /// A ten-over chase, running between the wickets.
    pub fn new(difficulty: Difficulty, hand: Hand, seed: u64) -> Innings {
        Innings::of(Format::default(), difficulty, hand, seed)
    }

    pub fn of(format: Format, difficulty: Difficulty, hand: Hand, seed: u64) -> Innings {
        Innings {
            difficulty,
            keen: false,
            format,
            order: vec![
                Guard {
                    hand,
                    ..Guard::default()
                };
                usize::from(format.wickets()) + 1
            ],
            target: Some(difficulty.target(format)),
            runs: 0,
            wickets: 0,
            balls: 0,
            log: Vec::new(),
            wagon: Vec::new(),
            chosen: None,
            last: None,
            seed,
            rng: Rng::new(seed),
        }
    }

    /// The first innings of a two-player match: no target, it sets one.
    pub fn setting(format: Format, difficulty: Difficulty, hand: Hand, seed: u64) -> Innings {
        Innings {
            target: None,
            ..Innings::of(format, difficulty, hand, seed)
        }
    }

    /// An innings a player bowls at `level`, `style` first, to a computer that
    /// chases a target. An easy one has a poor batter and a fine field.
    pub fn defending(
        format: Format,
        level: Difficulty,
        hand: Hand,
        style: &'static Style,
        seed: u64,
    ) -> Innings {
        Innings {
            target: Some(level.defends(format)),
            chosen: Some(style),
            ..Innings::of(format, level.flipped(), hand, seed)
        }
    }

    /// Has whoever is `place` in the order bat like this.
    pub fn take_guard(&mut self, place: usize, guard: Guard) {
        if let Some(g) = self.order.get_mut(place) {
            *g = guard;
        }
    }

    /// Draws the hands of a computer's side, all built like this.
    pub fn draw_order(&mut self, build: Build) {
        let mut rng = Rng::new(self.seed ^ ORDER);
        for g in &mut self.order {
            g.hand = if rng.chance(0.35) {
                Hand::Left
            } else {
                Hand::Right
            };
            // Drawn when a side was mixed: the hands after it hang on it.
            rng.unit();
            g.build = build;
        }
    }

    pub fn order(&self) -> &[Guard] {
        &self.order
    }

    /// How whoever is `place` in the order bats.
    pub fn guard(&self, place: usize) -> Guard {
        self.order[place.min(self.order.len() - 1)]
    }

    /// Who is in for the next ball.
    pub fn crease(&self) -> Crease {
        scorecard::crease(&self.log)
    }

    /// Whoever faces the next ball.
    pub fn facing(&self) -> Guard {
        self.guard(self.crease().facing)
    }

    pub fn hand(&self) -> Hand {
        self.facing().hand
    }

    /// The room the batter who is in gets.
    pub fn tolerance(&self) -> Tolerance {
        let usual = self.facing().batter.tolerance(self.difficulty);
        if !self.keen || self.bowled_by_player() {
            return usual;
        }
        Tolerance {
            misread: usual.misread * LATER,
            beaten: usual.beaten * BEATS,
            ..usual
        }
    }

    /// Whether no ball of the over to come has been bowled, fair or not.
    pub fn new_over(&self) -> bool {
        self.balls.is_multiple_of(BALLS_PER_OVER)
            && self.log.last().is_none_or(|e| e.extra.is_none())
    }

    /// Has `style` bowl the over, if a player chooses and it is not begun.
    pub fn choose(&mut self, style: &'static Style) {
        if self.chosen.is_some() && self.new_over() {
            self.chosen = Some(style);
        }
    }

    /// The balls bowled since `balls` that count had been, extras and all.
    pub fn since(&self, balls: u8) -> &[Entry] {
        let mut left = balls;
        let from = self.log.iter().position(|e| {
            let there = left == 0;
            left -= u8::from(!there && e.extra.is_none());
            there
        });
        from.map_or(&[], |k| &self.log[k..])
    }

    fn over(&self) -> u8 {
        self.balls / BALLS_PER_OVER
    }

    /// Whether a player bowls it.
    pub fn bowled_by_player(&self) -> bool {
        self.chosen.is_some()
    }

    /// Who bowls the next ball.
    pub fn style(&self) -> &'static Style {
        if let Some(style) = self.chosen {
            return style;
        }
        let plan = self.format.plan();
        &ATTACK[plan[usize::from(self.over()).min(plan.len() - 1)]]
    }

    pub fn bowler(&self) -> Bowler {
        self.style().kind
    }

    pub fn bowl(&mut self) -> Delivery {
        let style = self.style();
        let (over, hand) = (self.over(), self.hand());
        let mut d = Delivery::bowled_by(
            &mut self.rng,
            self.difficulty.bowling(self.keen),
            style,
            over >= self.format.death(),
            hand,
        );
        d.field = self.set_field();
        d
    }

    /// The ball a player lets go as `release`, where their level forgives
    /// `window` seconds either side.
    pub fn release(&mut self, release: Release, window: f32) -> Delivery {
        let (style, hand) = (self.style(), self.hand());
        let mut d = Delivery::released(&mut self.rng, style, release, window, hand);
        d.field = self.field_for(release.grip, release.action);
        d
    }

    /// The field that suits a ball a player holds with `grip`.
    pub fn field_for(&self, grip: &Grip, action: Action) -> [Fielder; 11] {
        self.field_against(Does::of(grip, action, self.hand()), action)
    }

    /// The field for a ball that `does` this.
    pub fn field_against(&self, does: Does, action: Action) -> [Fielder; 11] {
        let mut rng = self.field_chance(self.over());
        let powerplay = self.powerplay();
        let plan = Plan::against(self.bowler(), powerplay, does, &mut rng);
        let mut field = fielding::set(&plan, self.hand(), powerplay, &self.wagon, None);
        // They follow through to the side they bowl from.
        for f in field.iter_mut().filter(|f| f.role == Role::Bowler) {
            f.at.x = f.at.x.abs() * action.lane();
            f.from = f.at;
        }
        field
    }

    fn powerplay(&self) -> bool {
        self.over() < self.format.powerplay()
    }

    /// The most fielders who may be outside the ring for the next ball.
    pub fn most_out(&self) -> usize {
        fielding::most_out(self.powerplay())
    }

    /// The field for the next ball.
    fn set_field(&mut self) -> [Fielder; 11] {
        let (over, kind) = (self.over(), self.bowler());
        // Between balls of an over the field shifts a step; a new over, a
        // new bowler, and a new plan for them, but the strokes so far still
        // tell on it.
        let powerplay = self.powerplay();
        let hand = self.hand();
        let same = self.last.filter(|f| f.over == over);
        let plan = same.map_or_else(|| self.plan(over, kind, powerplay), |f| f.plan);
        // It changes over whole for a batter of the other hand.
        let was = same.filter(|f| f.hand == hand).map(|f| f.at);
        let at = fielding::set(&plan, hand, powerplay, &self.wagon, was.as_ref());
        self.last = Some(Field {
            over,
            hand,
            plan,
            at,
        });
        at
    }

    fn field_chance(&self, over: u8) -> Rng {
        Rng::new(self.seed ^ FIELD.wrapping_mul(u64::from(over) + 2))
    }

    /// The field for `over`, by chance of its own, so that what is bowled
    /// does not hang on it. No two overs running have the same.
    fn plan(&self, over: u8, kind: Bowler, powerplay: bool) -> Plan {
        let first = Rng::new(self.seed ^ FIELD).range(0.0, 12.0) as usize;
        let mut rng = self.field_chance(over);
        Plan::drawn(kind, powerplay, first + usize::from(over), &mut rng)
    }

    /// Plays `delivery` and scores it.
    pub fn play(&mut self, delivery: &Delivery, stance: Stance, shot: Option<Shot>) -> Played {
        let level = (self.tolerance(), self.difficulty.fielding());
        let (by, hand) = (delivery.style, self.hand());
        let played = play_with(delivery, stance, shot, level, &mut self.rng);
        let extra = played.extra;
        self.balls += u8::from(extra.is_none());
        self.runs += u16::from(extra.is_some());
        self.runs += played.outcome.runs();
        if matches!(played.outcome, Outcome::Out(_)) {
            self.wickets += 1;
        }
        let catcher = match played.outcome {
            Outcome::Out(Dismissal::Caught { by }) => Some(delivery.field[by].name),
            _ => None,
        };
        self.log.push(Entry {
            outcome: played.outcome,
            extra,
            by,
            catcher,
            run_out: played.run_out(),
        });
        if let Some(hit) = played.stroked.and_then(|s| s.hit) {
            let runs = played.outcome.runs().min(6) as u8;
            self.wagon.push(Scored::new(hit.vel, hand, runs));
        }
        played
    }

    /// Scores `played`, the last ball, again, with runs called at these
    /// times. Without running, only the boundaries count.
    pub fn call(&mut self, played: &mut Played, calls: &[f32]) {
        if !self.format.running {
            return;
        }
        let was = played.outcome;
        played.call(calls);
        let is = played.outcome;
        let out = |o: Outcome| u8::from(matches!(o, Outcome::Out(_)));
        self.runs = self.runs - was.runs() + is.runs();
        self.wickets = self.wickets - out(was) + out(is);
        if let Some(last) = self.log.last_mut() {
            last.outcome = is;
            last.run_out = played.run_out();
        }
        if let Some(last) = self.wagon.last_mut()
            && played.bat.is_some()
        {
            last.runs = is.runs().min(6) as u8;
        }
    }

    /// `play`, by a careful batter who calls the runs that are there: the
    /// first `react` seconds after the hit, each with `margin` to spare.
    pub fn play_carefully(
        &mut self,
        delivery: &Delivery,
        stance: Stance,
        shot: Option<Shot>,
        (react, margin): (f32, f32),
    ) -> Played {
        let mut played = self.play(delivery, stance, shot);
        if let (Some(hit), Some(throw)) = (played.bat, played.throw) {
            let calls = running::careful(&throw, hit, react, margin);
            self.call(&mut played, &calls);
        }
        played
    }

    pub fn status(&self) -> Status {
        let done = self.wickets >= self.format.wickets() || self.balls >= self.format.balls();
        match self.target {
            Some(t) if self.runs >= t => Status::Won,
            Some(_) if done => Status::Lost,
            None if done => Status::Closed,
            _ => Status::Batting,
        }
    }

    pub fn balls_left(&self) -> u8 {
        self.format.balls().saturating_sub(self.balls)
    }

    /// How each batter who has come in has done, in order.
    pub fn batting_card(&self) -> Vec<Batted> {
        scorecard::batting(&self.log, self.order.len())
    }

    /// How each bowler has done, in the order they came on.
    pub fn bowling_card(&self) -> Vec<Bowled> {
        scorecard::bowling(&self.log)
    }

    /// Runs no batter made: a no-ball and a wide are one each.
    pub fn extras(&self) -> u16 {
        self.log.iter().filter(|e| e.extra.is_some()).count() as u16
    }

    /// Runs still wanted, when there is a target.
    pub fn needed(&self) -> Option<u16> {
        self.target.map(|t| t.saturating_sub(self.runs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How soon a careful batter calls, and what they leave to spare.
    const CAREFUL: (f32, f32) = (0.5, 0.35);

    #[test]
    fn leaving_every_ball_loses_and_the_innings_ends() {
        let mut innings = Innings::new(Difficulty::Easy, Hand::Right, 4);
        let stance = Stance::new(Hand::Right);
        while innings.status() == Status::Batting {
            let d = innings.bowl();
            innings.play(&d, stance, None);
        }
        assert_eq!(innings.status(), Status::Lost);
        assert!(
            innings.balls <= innings.format.balls() && innings.wickets <= innings.format.wickets()
        );
    }

    #[test]
    fn setting_a_target_closes_and_is_never_won_or_lost() {
        let format = Format {
            overs: 2,
            running: true,
        };
        let mut innings = Innings::setting(format, Difficulty::Easy, Hand::Right, 4);
        let stance = Stance::new(Hand::Right);
        while innings.status() == Status::Batting {
            let d = innings.bowl();
            innings.play(&d, stance, None);
        }
        assert_eq!(innings.status(), Status::Closed);
        assert_eq!(innings.needed(), None);
    }

    #[test]
    fn five_bowlers_bowl_two_overs_each_and_one_over_is_one_bowler() {
        let mut innings = Innings::new(Difficulty::Medium, Hand::Right, 2);
        innings.target = None;
        let mut overs: Vec<&str> = Vec::new();
        for ball in 0..Format::default().balls() {
            let d = innings.bowl();
            if ball % BALLS_PER_OVER == 0 {
                overs.push(d.style.name);
            } else {
                assert_eq!(Some(&d.style.name), overs.last());
            }
            innings.play(&d, Stance::new(Hand::Right), None);
            innings.wickets = 0;
        }
        for style in &ATTACK {
            let n = overs.iter().filter(|&&o| o == style.name).count();
            assert_eq!(n, 2, "{}", style.name);
        }
        assert!(overs.windows(2).all(|w| w[0] != w[1]), "{overs:?}");
    }

    #[test]
    fn each_way_of_holding_it_has_a_field_of_its_own() {
        for style in &ATTACK {
            for hand in [Hand::Right, Hand::Left] {
                for arm in [Hand::Right, Hand::Left] {
                    let level = Difficulty::Medium;
                    let i = Innings::defending(Format::default(), level, hand, style, 8);
                    let action = Action { arm, around: false };
                    let does = |g: &Grip| Does::of(g, action, hand);
                    for (k, a) in style.grips.iter().enumerate() {
                        assert_eq!(i.field_for(a, action), i.field_against(does(a), action));
                        for b in &style.grips[..k] {
                            assert_ne!(does(a), does(b), "{} {}", a.name, b.name);
                            assert_ne!(i.field_for(a, action), i.field_for(b, action));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_short_game_ends_on_its_overs_and_without_running_only_boundaries_count() {
        use crate::shot::{Key, ideal};
        for overs in Format::OVERS {
            for running in [true, false] {
                let format = Format { overs, running };
                let mut innings = Innings::of(format, Difficulty::Easy, Hand::Right, 3);
                innings.target = None;
                let stance = Stance::new(Hand::Right);
                let mut played = 0;
                while innings.status() == Status::Batting {
                    let d = innings.bowl();
                    let shot = ideal(&d.flight, &stance).map(|(at, stroke)| Shot {
                        how: crate::shot::Manner::FULL,
                        key: *Key::ALL
                            .iter()
                            .find(|k| k.strokes(Hand::Right).contains(&stroke))
                            .expect("a key plays it"),
                        soft: false,
                        pressed: at + 0.03,
                    });
                    let outcome = innings.play_carefully(&d, stance, shot, CAREFUL).outcome;
                    if !running {
                        assert!(!matches!(outcome, Outcome::Runs(_)), "{outcome:?}");
                    }
                    innings.wickets = 0;
                    played += 1;
                }
                assert_eq!(played, usize::from(overs) * 6, "{format:?}");
                assert_eq!(innings.balls_left(), 0);
            }
        }
        // Fewer wickets in a shorter game.
        let wickets = Format::OVERS.map(|overs| {
            Format {
                overs,
                running: true,
            }
            .wickets()
        });
        assert_eq!(wickets, [3, 5, 10]);
    }

    /// The outcomes of `balls` balls, each played on the right key and
    /// pressed near the moment, as a share each: dots, ones, twos, fours,
    /// sixes, wickets, and the runs an over.
    fn mix(difficulty: Difficulty, balls: usize) -> [f32; 7] {
        use crate::rand::normal;
        use crate::shot::{Key, ideal};
        let stance = Stance::new(Hand::Right);
        let mut rng = Rng::new(5);
        let mut n = [0.0; 7];
        let mut innings = Innings::new(difficulty, Hand::Right, 1);
        for ball in 0..balls {
            if ball % usize::from(Format::default().balls()) == 0 {
                innings = Innings::new(difficulty, Hand::Right, ball as u64);
                innings.target = None;
            }
            let d = innings.bowl();
            let shot = ideal(&d.flight, &stance).map(|(at, stroke)| Shot {
                how: crate::shot::Manner::FULL,
                key: Key::ALL
                    .into_iter()
                    .find(|k| k.strokes(Hand::Right).contains(&stroke))
                    .unwrap_or(Key::Right),
                soft: false,
                pressed: at + normal(&mut rng) * 0.07,
            });
            let p = innings.play_carefully(&d, stance, shot, CAREFUL);
            let k = match p.outcome {
                Outcome::Dot => 0,
                Outcome::Runs(1) => 1,
                Outcome::Runs(_) => 2,
                Outcome::Four => 3,
                Outcome::Six => 4,
                Outcome::Out(_) => 5,
            };
            n[k] += 1.0;
            n[6] += f32::from(p.outcome.runs());
        }
        let share = n.map(|c| c / balls as f32);
        [
            share[0],
            share[1],
            share[2],
            share[3],
            share[4],
            share[5],
            share[6] * 6.0,
        ]
    }

    #[test]
    fn hard_scores_like_real_cricket() {
        let [dots, ones, twos, fours, sixes, outs, rate] = mix(Difficulty::Hard, 6000);
        let within = |name: &str, v: f32, lo: f32, hi: f32| {
            assert!((lo..=hi).contains(&v), "{name} {v:.3} not in {lo}..{hi}");
        };
        within("dots", dots, 0.27, 0.55);
        within("ones", ones, 0.2, 0.43);
        within("twos", twos, 0.03, 0.12);
        within("fours", fours, 0.06, 0.18);
        within("sixes", sixes, 0.01, 0.07);
        within("wickets", outs, 0.02, 0.09);
        within("an over", rate, 5.0, 9.0);
    }

    /// Of 4000 balls on Easy, `across` from the usual stance, pressed on
    /// the moment: the share of the hits not straight that go to a
    /// right-hander's leg side, and of all balls that are pulled.
    fn to_leg(across: f32) -> [f32; 2] {
        use crate::shot::{Key, Stroke, ideal_on};
        let mut stance = Stance::new(Hand::Right);
        stance.stand(across, 0.0);
        let mut innings = Innings::new(Difficulty::Easy, Hand::Right, 1);
        let [mut leg, mut off, mut pulled] = [0.0; 3];
        const BALLS: u32 = 4000;
        for ball in 0..BALLS {
            if ball % 60 == 0 {
                innings = Innings::new(Difficulty::Easy, Hand::Right, ball.into());
            }
            let d = innings.bowl();
            let shot = ideal_on(&d.flight, &stance, Some(Key::Any)).map(|(at, _)| Shot {
                how: crate::shot::Manner::FULL,
                key: Key::Any,
                soft: false,
                pressed: at,
            });
            let Some(s) = innings.play(&d, stance, shot).stroked else {
                continue;
            };
            pulled += f32::from(u8::from(s.stroke.pulls() && s.stroke != Stroke::Sweep));
            if let Some(hit) = s.hit {
                let way = hit.vel.x.atan2(hit.vel.z);
                leg += f32::from(u8::from(way > 0.2));
                off += f32::from(u8::from(way < -0.2));
            }
        }
        [leg / (leg + off), pulled / BALLS as f32]
    }

    #[test]
    fn the_ball_goes_to_both_sides_and_a_step_across_chooses_one() {
        let [leg, pulled] = to_leg(0.0);
        assert!((0.4..=0.55).contains(&leg), "{leg} to leg");
        assert!(pulled >= 0.08, "{pulled} pulled");
        let [leg, _] = to_leg(-0.3);
        assert!(leg >= 0.65, "stepping right, {leg} to leg");
        let [leg, _] = to_leg(0.3);
        assert!(leg <= 0.35, "stepping left, {leg} to leg");
    }

    #[test]
    fn each_over_has_a_field_of_its_own_and_the_balls_do_not_change_with_it() {
        let stance = Stance::new(Hand::Right);
        let mut innings = Innings::new(Difficulty::Easy, Hand::Right, 11);
        innings.target = None;
        let mut fields: Vec<[Fielder; 11]> = Vec::new();
        for ball in 0..60 {
            let d = innings.bowl();
            if ball % BALLS_PER_OVER == 0 {
                fields.push(d.field);
            }
            innings.play(&d, stance, None);
            innings.wickets = 0;
        }
        for (k, a) in fields.iter().enumerate() {
            for b in &fields[k + 1..] {
                assert_ne!(a.map(|f| f.at), b.map(|f| f.at));
            }
        }
        let first = |seed| Innings::new(Difficulty::Easy, Hand::Right, seed).bowl();
        assert_eq!(first(3), first(3));
        assert_ne!(first(3).field, first(4).field);
    }

    #[test]
    fn easy_scores_faster_and_loses_fewer_wickets_than_hard() {
        let easy = mix(Difficulty::Easy, 900);
        let hard = mix(Difficulty::Hard, 900);
        assert!(
            easy[6] > hard[6] + 2.0,
            "{} vs {} an over",
            easy[6],
            hard[6]
        );
        assert!(easy[5] < hard[5], "{} vs {} out", easy[5], hard[5]);
    }

    /// Bowls one ball to a batter who leaves it, let go this late.
    fn ball(innings: &mut Innings, late: Option<f32>, x: f32) -> Played {
        let release = Release {
            spot: glam::Vec2::new(x, 5.0),
            grip: &innings.style().grips[0],
            action: Default::default(),
            late,
        };
        let d = innings.release(release, 0.1);
        innings.play(&d, Stance::new(innings.hand()), None)
    }

    #[test]
    fn extras_score_a_run_and_never_use_up_a_ball() {
        let format = Format::default();
        let mut innings = Innings::defending(format, Difficulty::Easy, Hand::Right, &ATTACK[2], 5);
        for n in 1..=4 {
            assert_eq!(ball(&mut innings, None, -0.3).extra, Some(Extra::NoBall));
            assert_eq!(ball(&mut innings, Some(0.0), -2.0).extra, Some(Extra::Wide));
            assert_eq!((innings.balls, innings.runs), (0, 2 * n));
        }
        assert_eq!(innings.since(0).len(), 8);
        while innings.balls < 6 {
            ball(&mut innings, Some(-0.02), -0.4);
        }
        let over = innings.since(0);
        assert_eq!(over.iter().filter(|e| e.extra.is_none()).count(), 6);
        assert_eq!(innings.since(6), []);
        ball(&mut innings, None, -0.3);
        assert_eq!(innings.since(6).len(), 1);
    }

    #[test]
    fn a_bowler_is_chosen_for_an_over_and_kept_to_its_end() {
        let format = Format::default();
        let mut innings = Innings::defending(format, Difficulty::Easy, Hand::Right, &ATTACK[0], 5);
        innings.choose(&ATTACK[4]);
        assert_eq!(innings.style().name, ATTACK[4].name);
        ball(&mut innings, None, -0.3);
        innings.choose(&ATTACK[1]);
        assert_eq!(innings.style().name, ATTACK[4].name, "a no-ball began it");
        while innings.balls < 6 {
            innings.choose(&ATTACK[1]);
            assert_eq!(innings.style().name, ATTACK[4].name);
            ball(&mut innings, Some(0.0), -0.4);
            innings.wickets = 0;
        }
        innings.choose(&ATTACK[1]);
        assert_eq!(innings.style().name, ATTACK[1].name);
        let mut chase = Innings::new(Difficulty::Easy, Hand::Right, 5);
        chase.choose(&ATTACK[4]);
        assert_eq!(chase.style().name, ATTACK[0].name, "the game picks its own");
    }
}
