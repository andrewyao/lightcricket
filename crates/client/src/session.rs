//! The game from the player's side: the menu, each ball from run-up to
//! replay, and the result. It holds no clock of its own: every call says
//! what time it is, in seconds.

use glam::Vec2;

use game::batter::{Batter, Build, Guard};
use game::book::Common;
use game::bot::Bot;
use game::delivery::{Action, Delivery};
use game::difficulty::Difficulty;
use game::innings::{BALLS_PER_OVER, Entry, Format, Innings, Status};
use game::play::{Extra, Outcome, Played};
use game::rand::Rng;
use game::running::{self, Judgement};
use game::shot::{self, Contact, Key, Manner, Shot, Stroke};
use game::stance::{ACROSS_STEP, FORWARD_STEP, Hand, Stance};
use game::umpire::{self, Dismissal};

use crate::camera::{self, Clear, Cut, Eyes};
use crate::cup::{Cup, ROUNDS};
pub use crate::fixture::Players;
use crate::fixture::{self, Play, Team, Turn, Who, Won};
use crate::kept::Match;
use crate::nation::{Nation, Sides};
use crate::people::run_up;
use crate::spell::{self, GREEN, Spell, Stage};
use crate::swing::Backlift;
use crate::{phone, pull};

/// What the player did.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Input {
    Shot {
        key: Key,
        soft: bool,
    },
    /// A shot swung with a phone, and how. Told of again with the same
    /// time, it is the same swing, better known.
    Swung {
        key: Key,
        soft: bool,
        how: Manner,
    },
    /// The phone's screen tapped, as the ball seemed to leave the hand.
    Tapped,
    /// How late the player acts on what they see, in seconds, or `None` to
    /// find out before the next game batted with a phone.
    Lag(Option<f32>),
    /// Arrow keys: across (+ to the screen left), and down the pitch.
    Nudge(i32, i32),
    /// Where the player's own steps, seen by a camera, put the batter:
    /// across and down the pitch, in metres.
    Stand(f32, f32),
    /// The camera has the measure of the player, their poses copied.
    Posed,
    /// Copy the poses again: the player or the camera has moved.
    Repose,
    /// Space or Enter: start, skip the replay, carry on.
    Go,
    /// One press of a key or the button to run, or run one more, with the
    /// ball hit. Two in quick succession count for more.
    Run,
    /// Quit to the menu.
    Back,
    Difficulty(Difficulty),
    /// The hand the batter this far down the order bats with: an opener, or
    /// whoever comes in next.
    Hand(usize, Hand),
    /// Having won the toss, whether to bat first.
    BatFirst(bool),
    /// Whether the match is played by men or by women, both sides alike.
    Side(Build),
    /// Once a match is over, goes on: to the knockout, then to its next match.
    /// If there is none, plays again: the same draw and level.
    Again,
    /// Starts a match afresh: with one kept, first opens the menu to choose it.
    New,
    /// The side you bat for: Player 1's, in a two-player match.
    Nation(Nation),
    /// Player 2's side.
    Rival(Nation),
    Players(Players),
    Batting(Batting),
    Person(Person),
    /// How many overs the next game lasts.
    Overs(u8),
    /// Whether the batters run between the wickets next game.
    Running(bool),
    /// Whether to bat, bowl or both.
    Play(Play),
    /// Who bowls, of `spell::BOWLERS`, before an over.
    Bowler(usize),
    /// The arm they bowl with, chosen with them.
    Arm(Hand),
    /// Whether they bowl around the wicket.
    Around(bool),
    /// Who comes in for a batter who is out.
    Batter(Batter),
    /// How the ball is held, of the bowler's grips.
    Grip(usize),
    /// Where on the pitch a ball the player bowls is meant to land, (x, z).
    Aim(Vec2),
    /// Goes back to who bowls, before the first ball of the over.
    Rebowl,
    /// Come in to bowl, then let go of the ball.
    Bowl,
}

/// Where a ball is watched from: the player's own eyes, or behind them.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Person {
    #[default]
    First,
    Third,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Menu,
    /// The coin has come down for this side, since then. A player whose side it
    /// is chooses; the computer has chosen.
    Toss {
        since: f64,
        won: Team,
    },
    /// Before a player's side bats, since then: who opens, and how.
    Openers {
        since: f64,
    },
    /// Before a game played to a camera: the player copies poses, for it to
    /// have the measure of them (see `crate::eye`).
    Poses,
    /// Before a first game batted with a phone: balls nobody plays, the
    /// player tapping the phone as each leaves the hand, to find their lag.
    Calibrate {
        /// How late each tap was, in seconds.
        taps: Vec<f32>,
        /// Whether this ball has had its tap.
        tapped: bool,
        /// Balls bowled, this one with them.
        balls: u8,
    },
    /// Before a game batted with a phone: the player swings and sees what
    /// the batter makes of it, `until` the first ball.
    Practice {
        until: f64,
        /// What the last swing was.
        did: Option<String>,
    },
    /// A ball, from the pause before the run-up until it is dead.
    Ball,
    Replay {
        start: f64,
        cuts: Vec<Cut>,
    },
    /// A batter is out, since then, and the player picks who is next.
    NextBatter {
        since: f64,
    },
    /// Between two innings.
    Break,
    Over,
}

/// How a finger or the mouse plays a stroke: the moment it goes down, by
/// pulling back and letting go (see `crate::pull`), or by a flick the way
/// to hit (see `crate::push`). Or a phone, swung as the bat (see
/// `crate::phone`). Or a camera, that moves the batter as the player steps
/// (see `crate::eye`), the stroke played as with `Click`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Batting {
    #[default]
    Click,
    Pull,
    Push,
    Phone,
    Camera,
}

/// How long after a phone starts to swing its bat starts down, in seconds,
/// were the phone's word instant: so that when the swing is first told of,
/// 0.04 to 0.15 s on, the ball is not yet at the bat even if the swing is a
/// little late, and is only just there when it is told of again. What the word takes to
/// come is added, up to `MOST_WAIT`. The timing slider runs this much ahead.
const PHONE_SWING: f32 = 0.09;
const MOST_WAIT: f32 = 0.2;
/// How long after the bat meets the ball a phone's swing can still change
/// how it was hit, in seconds: the ball has hardly left.
const STILL: f32 = 0.05;

/// The most of a player's lag a phone's swing is judged sooner by, in
/// seconds: a swing any later is told of when the ball has gone by. The
/// timing slider runs ahead by what is left, up to `MOST_SOONER`.
const CREDIT_MOST: f32 = 0.07;
const MOST_SOONER: f32 = 0.1;

/// How long after the release a ball to tap to is done with, in seconds.
const TAP_WAIT: f64 = 1.0;
/// The most balls bowled to tap to, for a player who misses some.
const TAP_BALLS: u8 = 10;

/// How long a phone batter practises before the first ball, in seconds.
pub const PRACTICE: f64 = 20.0;
/// How long a practice swing takes, back to the stance.
const PRACTICE_SWING: f32 = 1.8;

/// The next step of a pull or a push, for a batter who has not timed one
/// yet.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Coach {
    Drag,
    LetGo,
    Flick,
    Swing,
}

/// A run there for the calling.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Running {
    /// How many have been called.
    pub called: usize,
    /// Whether another can be yet: not until the batters have crossed.
    pub ready: bool,
    /// What the other batter says to it.
    pub call: Judgement,
    /// What is heard from them: the same, then their yes as they both go.
    pub says: Option<Judgement>,
    /// Whether it has just been pressed for, and another press makes two.
    pub pressed: bool,
}

/// Seconds the other batter's yes is heard for once they both go.
const YES_HEARD: f32 = 0.9;

/// The most seconds between two presses that count together.
const DOUBLE: f32 = 0.4;

/// Something to hear, or on the iPhone to feel.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Sound {
    /// Bat on ball: 0 to 1, how sweetly.
    Bat(f32),
    Pads,
    Stumps,
    Crowd(f32),
    /// A four or a six, as its banner shows: felt, not heard.
    Boundary {
        six: bool,
    },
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
/// And before one the player has told to.
const SETS_OFF: f32 = 1.3;
/// Seconds before the ball is away that a fielder changing places must be there.
const IN_PLACE: f32 = 0.5;
/// Seconds the view takes to draw back to them from the pitch, before they set
/// off.
const DRAWS_BACK: f32 = 1.2;
/// Seconds before a press takes a card as it stands: one meant for what came
/// before it is not.
const WALKS_OUT: f64 = 0.5;
/// And before one leaves the result, which is there to be read.
const SINKS_IN: f64 = 1.5;
/// Sets the toss apart from the other draws.
const COIN: u64 = 0x5851_f42d_4c95_7f2d;
/// The least time the bat takes to follow a pull all the way up, or down.
const LIFT_TIME: f32 = 0.12;
/// How long the result shows before the replay.
const BANNER: f32 = 1.6;
/// And longer when the umpire has something to signal.
const SIGNAL: f32 = 0.9;

/// Who opens until a player says otherwise.
const OPENERS: [Guard; 2] = [
    Guard {
        hand: Hand::Right,
        batter: Batter::AllRounder,
        build: Build::Man,
    },
    Guard {
        hand: Hand::Left,
        batter: Batter::AllRounder,
        build: Build::Man,
    },
];

/// What `Session::progress` goes by.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Progress {
    counts: [usize; 3],
    score: (u16, u8),
    guards: [Guard; 2],
    action: Action,
    /// Whether the ball is away, and played.
    away: (bool, bool),
    phase: std::mem::Discriminant<Phase>,
    kept: bool,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub difficulty: Difficulty,
    pub players: Players,
    pub play: Play,
    /// Whether men or women play, on both sides.
    pub build: Build,
    /// The innings of this match, and which it is up to.
    pub turns: Vec<Turn>,
    pub turn: usize,
    /// The innings that are over.
    pub done: Vec<Innings>,
    /// Player 1's side, and the other.
    pub teams: [Nation; 2],
    pub spell: Spell,
    pub batting: Batting,
    /// How long a phone's word takes to come, in seconds.
    word: f32,
    /// How late the player acts on what they see, in seconds, once found.
    pub lag: Option<f32>,
    /// When the phone's swing being played was first told of, from release.
    pub told: Option<f32>,
    /// When the phone's swing being played began.
    swung: Option<f64>,
    /// Whether the camera has the measure of whoever bats.
    posed: bool,
    /// Who opens for Player 1 and for Player 2, kept from game to game.
    pub openers: [[Guard; 2]; 2],
    pub format: Format,
    /// Who bats now and who bowls.
    pub sides: Sides,
    pub innings: Innings,
    /// The innings as it stood before this ball.
    pub before: Innings,
    pub stance: Stance,
    step_to: Stance,
    step_velocity: Vec2,
    pub delivery: Delivery,
    /// The clock when the ball leaves the hand.
    pub release: f64,
    pub shot: Option<Shot>,
    pub played: Option<Played>,
    /// When each run was called, by ball time.
    calls: Vec<f32>,
    /// When the batters last turned one down, by ball time.
    run_pressed: Option<f32>,
    pub phase: Phase,
    pub eyes: Eyes,
    pub person: Person,
    /// Whether the player has a touch screen rather than a mouse.
    pub touch: bool,
    /// Whether the player asks their device for less motion.
    pub still: bool,
    /// The part of the picture clear of the page's own things, for the pitch to
    /// be seen in as a spot on it is picked.
    pub clear: Clear,
    /// Whether the player bats with a finger or the mouse, not the keys.
    pub by_hand: bool,
    /// What holds the bat up, until a shot is played from there.
    pub backlift: Backlift,
    /// How far up the player is pulling the bat, if they are the one
    /// lifting it.
    pulled: Option<f32>,
    /// Where the batter stood and how the bat was held up at each tick of
    /// this ball, by ball time: what its replay shows.
    held: Vec<(f32, Stance, Backlift)>,
    /// What becomes of a ball left alone, from when it strikes the pads or
    /// the stumps. It is only to show: until the ball has gone by, a press
    /// still counts.
    passing: Option<Played>,
    /// Whether the batter has timed a pull or a push, and needs no more
    /// telling.
    learned: bool,
    ticked: f64,
    seed: u64,
    heard: f32,
    /// The match left unfinished, to go back to from the menu.
    pub kept: Option<Match>,
    /// The knockout the match is part of, for one player.
    pub cup: Option<Cup>,
    /// When the match was over, or the knockout was turned to from its result.
    ended: f64,
    /// Whether the knockout is up, after the result.
    pub at_the_cup: bool,
    /// Whether the menu is open on a new match, with one kept.
    pub anew: bool,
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
        let sides = Sides::drawn(Nation::default(), seed);
        Session {
            difficulty,
            players: Players::One,
            play: Play::default(),
            build: Build::default(),
            turns: fixture::turns(Players::One, Play::Bat, Team::First),
            turn: 0,
            done: Vec::new(),
            teams: [sides.batting, sides.fielding],
            spell: Spell::new(seed),
            batting: Batting::default(),
            openers: [OPENERS; 2],
            format,
            sides,
            before: innings.clone(),
            innings,
            stance: Stance::new(hand),
            step_to: Stance::new(hand),
            step_velocity: Vec2::ZERO,
            delivery,
            release: 0.0,
            shot: None,
            played: None,
            calls: Vec::new(),
            run_pressed: None,
            phase: Phase::Menu,
            eyes: Eyes::new(),
            person: Person::default(),
            touch: false,
            still: false,
            clear: Clear::default(),
            backlift: Backlift::Timed,
            by_hand: true,
            word: 0.0,
            lag: None,
            told: None,
            swung: None,
            posed: false,
            pulled: None,
            held: Vec::new(),
            passing: None,
            learned: false,
            ticked: 0.0,
            seed,
            heard: f32::NEG_INFINITY,
            kept: None,
            cup: Some(Cup::drawn(sides.batting, seed)),
            ended: f64::NEG_INFINITY,
            at_the_cup: false,
            anew: false,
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
        self.done.clear();
        if self.play == Play::Both {
            let heads = Rng::new(self.seed ^ COIN).chance(0.5);
            let won = if heads { Team::First } else { Team::Second };
            self.phase = Phase::Toss { since: now, won };
            return;
        }
        self.line_up(Team::First);
        self.begin(0, now);
    }

    /// Whether the result has been up long enough that a press is meant for it,
    /// and not for the last ball.
    pub fn sunk_in(&self, now: f64) -> bool {
        now - self.ended >= SINKS_IN
    }

    /// Whether there is a knockout to go on to from the result. Nothing is said
    /// of it until its first match is won.
    pub fn cup_to_show(&self) -> bool {
        self.phase == Phase::Over && !self.at_the_cup && self.cup.is_some_and(|c| c.round > 0)
    }

    /// Whether the match is a player's lone chase.
    pub fn lone_chase(&self) -> bool {
        self.innings_to_play() == 1 && !self.bowling()
    }

    /// Whether the match is the last of the knockout: the computer's side plays
    /// that one a little better.
    fn in_the_final(&self) -> bool {
        self.cup.is_some_and(|c| c.round + 1 == ROUNDS)
    }

    /// Whether the player's side won the match that is over, if either did.
    fn knocks_out(&self) -> Option<bool> {
        match self.won() {
            Some(won) => won.team().map(|t| t == Team::First),
            None => Some((self.innings.status() == Status::Won) != self.bowling()),
        }
    }

    /// The match of the knockout that is next, or about to begin. The first is
    /// not kept: it is what the menu starts.
    fn due(&self) -> Option<Match> {
        let over = self.phase == Phase::Over;
        let cup = self.cup.filter(|c| c.going() && (over || c.round > 0))?;
        let (format, level, seed) = (self.format, self.difficulty, self.seed);
        let innings = match self.play {
            Play::Bat => Innings::of(format, level, Hand::Right, seed),
            Play::Bowl => Innings::defending(format, level, Hand::Right, self.spell.style(), seed),
            Play::Both => Innings::setting(format, level, Hand::Right, seed),
        };
        Some(Match {
            players: self.players,
            play: self.play,
            first: Team::First,
            turn: 0,
            teams: [self.teams[0], cup.opponent()],
            cup: Some(cup),
            level,
            action: self.spell.action,
            common: Common {
                format,
                build: self.build,
                seed,
            },
            done: Vec::new(),
            innings,
        })
    }

    /// On to the next match of the knockout. If there is none, the same draw is
    /// played again, or a new one once it is won. The openers go straight out
    /// as they were.
    fn again(&mut self, now: f64) {
        if self.cup_to_show() {
            self.at_the_cup = true;
            // A second press at once is for the card before.
            self.ended = now - SINKS_IN + WALKS_OUT;
            return;
        }
        if let Some(next) = self.due() {
            self.resume(next, now);
        } else {
            if let Some(cup) = &mut self.cup {
                *cup = if cup.champions() {
                    Cup::drawn(self.teams[0], self.seed)
                } else {
                    cup.afresh(self.seed)
                };
                self.teams[1] = cup.opponent();
            }
            self.line_up(Team::First);
            self.start(now);
        }
        if matches!(self.phase, Phase::Openers { .. }) {
            self.open_the_batting(now);
        }
    }

    /// The match as it is to be kept if play stops at `now`: a ball not yet let
    /// go is bowled again, and one that was counts, as left alone if it was not
    /// played at. Before a ball is bowled, or once it is over, only the next of
    /// a knockout.
    pub fn standing(&self, now: f64) -> Option<Match> {
        let away = self.phase == Phase::Ball && self.ball_time(now) > 0.0;
        let mut innings = match self.phase {
            Phase::Menu => return None,
            Phase::Toss { .. } | Phase::Over => return self.due(),
            Phase::Ball if !away && !(self.bowling() && self.played.is_some()) => {
                self.before.clone()
            }
            _ => self.innings.clone(),
        };
        if away && self.played.is_none() && !self.bowling() {
            innings.play(&self.delivery, self.stance, None);
        }
        let mut done = self.done.clone();
        if self.phase == Phase::Break {
            // It goes in again as the break is come back to.
            done.pop();
        }
        if self.turn == 0 && innings.log.is_empty() {
            return self.due();
        }
        Some(Match {
            players: self.players,
            play: self.play,
            first: self.turns[0].side,
            turn: self.turn,
            teams: self.teams,
            cup: self.cup,
            level: self.difficulty,
            action: self.spell.action,
            common: Common {
                format: self.format,
                build: self.build,
                seed: self.seed,
            },
            done,
            innings,
        })
    }

    /// Something that differs whenever `standing` may.
    pub fn progress(&self, now: f64) -> Progress {
        let i = &self.innings;
        let away = self.phase == Phase::Ball && self.ball_time(now) > 0.0;
        let guards = [self.newest(), i.crease().facing].map(|k| i.guard(k));
        Progress {
            counts: [self.turn, self.done.len(), i.log.len()],
            score: (i.runs, i.wickets),
            guards,
            action: self.spell.action,
            away: (away, self.played.is_some()),
            phase: std::mem::discriminant(&self.phase),
            kept: self.kept.is_some(),
        }
    }

    /// Takes up the match `kept` where it was left.
    fn resume(&mut self, kept: Match, now: f64) {
        let due = kept.due();
        self.cup = kept.cup;
        self.players = kept.players;
        self.play = kept.play;
        self.teams = kept.teams;
        self.difficulty = kept.level;
        self.format = kept.common.format;
        self.build = kept.common.build;
        self.seed = kept.common.seed;
        self.line_up(kept.first);
        if due {
            self.spell.action = kept.action;
            self.start(now);
            return;
        }
        self.take_sides(kept.turn);
        self.done = kept.done;
        self.innings = kept.innings;
        self.innings.keen = self.in_the_final();
        self.before = self.innings.clone();
        self.shot = None;
        self.told = None;
        self.played = None;
        self.delivery = self.innings.clone().bowl();
        self.stance = Stance::new(self.innings.hand());
        if self.bowling() {
            let by = self.innings.style();
            self.spell.take_over(by, kept.action, self.seed);
            self.next_ball(now);
        } else if self.innings.log.is_empty() {
            self.phase = Phase::Openers { since: now };
        } else {
            if matches!(
                self.innings.log.last(),
                Some(e) if matches!(e.outcome, Outcome::Out(_))
            ) {
                // Whoever comes in next is still to be asked for.
                self.before.wickets -= 1;
            }
            if self.innings.status() == Status::Batting {
                self.get_ready(false, now);
            } else {
                self.next_ball(now);
            }
        }
    }

    /// Whether the computer won this toss, and if so whether it bats first.
    pub fn computer_bats(&self) -> Option<bool> {
        match self.phase {
            Phase::Toss {
                won: Team::Second, ..
            } if self.players == Players::One => {
                Some(Rng::new(self.seed ^ COIN.rotate_left(17)).chance(0.5))
            }
            _ => None,
        }
    }

    /// Settles the toss that `won` won, to bat first or not.
    fn tossed(&mut self, won: Team, bat: bool, now: f64) {
        self.line_up(if bat { won } else { won.other() });
        self.begin(0, now);
    }

    /// Sets out the innings of a match with `first` batting first.
    fn line_up(&mut self, first: Team) {
        self.turns = fixture::turns(self.players, self.play, first);
        self.take_sides(0);
    }

    fn take_sides(&mut self, turn: usize) {
        self.turn = turn;
        let [first, second] = self.teams;
        self.sides = match self.turn().side {
            Team::First => Sides {
                batting: first,
                fielding: second,
            },
            Team::Second => Sides {
                batting: second,
                fielding: first,
            },
        };
    }

    /// The innings being played, or on the menu the first to be.
    pub fn turn(&self) -> Turn {
        self.turns[self.turn]
    }

    /// How many innings the match has.
    pub fn innings_to_play(&self) -> usize {
        self.turns.len()
    }

    /// Which side's player is playing.
    pub fn player(&self) -> Team {
        self.turn().player()
    }

    /// Starts the innings that is `turn` in the match.
    fn begin(&mut self, turn: usize, now: f64) {
        self.take_sides(turn);
        let target = fixture::chase(&self.turns, &self.done);
        let (format, level, seed) = (self.format, self.difficulty, self.seed);
        if self.bowling() {
            let style = self.spell.style();
            self.innings = Innings::defending(format, level, Hand::Right, style, seed);
            self.innings.draw_order(self.build);
            self.spell.bot = Bot::new(seed);
        } else {
            self.innings = Innings::of(format, level, Hand::Right, seed);
            for k in 0..self.innings.order().len() {
                let opener = self.openers[self.player() as usize].get(k).copied();
                let guard = Guard {
                    build: self.build,
                    ..opener.unwrap_or_default()
                };
                self.innings.take_guard(k, guard);
            }
        }
        if self.turns.len() > 1 {
            self.innings.target = target;
        }
        self.innings.keen = self.in_the_final();
        self.before = self.innings.clone();
        if self.bowling() {
            self.next_ball(now);
        } else {
            self.phase = Phase::Openers { since: now };
        }
    }

    /// The openers go out, a player's: to the first ball, or to whatever their
    /// way of batting needs before it.
    fn open_the_batting(&mut self, now: f64) {
        self.before = self.innings.clone();
        let again = self.turns[..self.turn]
            .iter()
            .any(|t| t.bat != Who::Computer);
        if again {
            // Someone else, of another size.
            self.learned = false;
            self.posed = false;
        }
        self.get_ready(again, now);
    }

    /// To the next ball, or whatever a player's way of batting needs first.
    /// Who bats may be `again` on a phone already set up.
    fn get_ready(&mut self, again: bool, now: f64) {
        match (self.batting, self.lag) {
            (Batting::Phone, None) if !again => self.calibrate(now, Vec::new(), 1),
            (Batting::Phone, Some(_)) if !again => self.practise(now, None),
            (Batting::Camera, _) if !self.posed => self.phase = Phase::Poses,
            _ => self.next_ball(now),
        }
    }

    /// Presses play at `now`, and goes past the toss, batting, and the openers.
    #[cfg(test)]
    pub fn open(&mut self, now: f64) {
        self.input(Input::Go, now);
        self.past_the_cards(now);
    }

    /// Takes every card shown before a ball as it stands.
    #[cfg(test)]
    fn past_the_cards(&mut self, now: f64) {
        while let Phase::Toss { since, .. }
        | Phase::Openers { since }
        | Phase::NextBatter { since } = &mut self.phase
        {
            *since = f64::NEG_INFINITY;
            self.input(Input::Go, now);
        }
        if self.choosing() {
            self.spell.stage = Stage::Mark;
        }
    }

    /// Whether the player bowls, to a batter of the computer's.
    pub fn bowling(&self) -> bool {
        self.turn().bowl != Who::Computer
    }

    /// Whether the bowler waits at the end of the run-up.
    pub fn at_the_mark(&self) -> bool {
        self.bowling() && self.phase == Phase::Ball && self.spell.stage == Stage::Mark
    }

    /// Whether the player is choosing who bowls the coming over.
    pub fn choosing(&self) -> bool {
        self.bowling()
            && self.phase == Phase::Ball
            && matches!(self.spell.stage, Stage::Choosing { .. })
    }

    /// Whether they may still go back to that.
    pub fn may_rebowl(&self) -> bool {
        self.at_the_mark() && self.innings.new_over()
    }

    /// How near the view is to the pitch at `t`, for the player to pick a spot
    /// on it: 1 at the mark, and back to 0 before the bowler comes in.
    pub fn zoomed(&self, t: f32) -> f32 {
        let (_, run) = run_up(self.delivery.bowler);
        match self.spell.stage {
            Stage::Mark if self.still => 1.0,
            Stage::Mark => self.spell.raised(),
            Stage::RunUp if !self.still => {
                self.spell.raised() * (1.0 - camera::smooth((t + run + SETS_OFF) / DRAWS_BACK))
            }
            _ => 0.0,
        }
    }

    /// Sends the field across for the choices as they are now.
    fn change_field(&mut self, now: f64) {
        self.spell.shift_field(&self.innings);
        self.wait(now);
    }

    /// Has the bowler wait at `now`, as the choices stand.
    fn wait(&mut self, now: f64) {
        self.delivery = self.spell.stand_in(&self.innings, self.difficulty);
        self.hold_off(now);
    }

    /// Puts the run-up off to start in a moment from `now`.
    fn hold_off(&mut self, now: f64) {
        let (_, run) = run_up(self.delivery.bowler);
        self.release = now + f64::from(run + SETS_OFF);
    }

    /// Lets the ball go `late`, and plays it out: the batter is the computer's.
    fn let_go(&mut self, late: Option<f32>) {
        self.delivery = self.spell.bowl(&mut self.innings, self.difficulty, late);
        let bot = &mut self.spell.bot;
        let (shot, played) = bot.bat(&mut self.innings, &self.delivery, self.stance);
        (self.shot, self.played) = (shot, Some(played));
        self.spell.stage = Stage::LetGo(late);
    }

    /// Bowls the player a ball to tap to, from `now`. It is no part of the
    /// match, whose own balls are not touched.
    fn calibrate(&mut self, now: f64, taps: Vec<f32>, balls: u8) {
        self.delivery = self.innings.clone().bowl();
        let (_, run) = run_up(self.delivery.bowler);
        // Not quite even, so that it is the bowler who is watched.
        let pause = [0.8, 0.4, 0.6][usize::from(balls) % 3];
        self.release = now + pause + f64::from(run);
        self.stance = Stance::new(self.innings.hand());
        self.step_to = self.stance;
        self.step_velocity = Vec2::ZERO;
        self.shot = None;
        self.told = None;
        self.played = None;
        self.eyes = Eyes::new();
        self.backlift = Backlift::Timed;
        self.phase = Phase::Calibrate {
            taps,
            tapped: false,
            balls,
        };
    }

    /// Takes guard with no ball to come, to swing the phone and watch, told
    /// `did` first.
    fn practise(&mut self, now: f64, did: Option<String>) {
        let until = now + PRACTICE;
        self.stance = Stance::new(self.innings.hand());
        self.shot = None;
        self.told = None;
        self.played = None;
        self.backlift = Backlift::Held(0.0);
        // Far enough off that nobody stirs for it.
        self.release = until + PRACTICE;
        self.phase = Phase::Practice { until, did };
    }

    /// Swings at nothing, from now, so that the whole of it is seen, though
    /// it is told of late.
    fn try_out(&mut self, key: Key, soft: bool, how: Manner, again: bool) {
        let hand = self.stance.hand;
        let shot = Shot {
            key,
            soft,
            how,
            pressed: match self.shot {
                Some(s) if again => s.pressed,
                _ => self.ball_time(self.ticked),
            },
        };
        self.shot = Some(shot);
        self.told = Some(shot.pressed);
        let name = match key.plain(hand) {
            Stroke::SquareCut if key.goes_over(hand) => "Cut over the top".to_owned(),
            s if key.lofts(hand) => format!("Lofted {}", s.name().to_lowercase()),
            s => s.name().to_owned(),
        };
        let did = Some(match swing_words(shot, hand) {
            Some(words) => format!("{name}: {words}"),
            None => name,
        });
        if let Phase::Practice { did: said, .. } = &mut self.phase {
            *said = did;
        }
    }

    /// Sets what the menu has chosen: who plays whom, and who is in first.
    fn set_up(&mut self) {
        self.cup = (self.players == Players::One).then(|| Cup::drawn(self.teams[0], self.seed));
        if let Some(cup) = self.cup {
            self.teams[1] = cup.opponent();
        }
        self.done.clear();
        self.line_up(Team::First);
    }

    /// Player 1's side, then the other.
    pub fn side(&self, team: Team) -> Nation {
        self.teams[team as usize]
    }

    /// Who is in for this ball, by their places in the order, and how each
    /// bats: whoever faces it, then the other.
    pub fn in_now(&self) -> [(usize, Guard); 2] {
        let i = match self.phase {
            Phase::Ball | Phase::Replay { .. } => &self.before,
            _ => &self.innings,
        };
        let c = i.crease();
        [c.facing, c.other].map(|k| (k, i.guard(k)))
    }

    /// Whoever came in last, by their place in the order.
    pub fn newest(&self) -> usize {
        let c = self.innings.crease();
        c.facing.max(c.other)
    }

    fn next_ball(&mut self, now: f64) {
        match self.innings.status() {
            Status::Batting => {}
            _ => {
                self.done.push(self.innings.clone());
                let over = self.done.len() == self.turns.len() || self.won().is_some();
                self.phase = if over { Phase::Over } else { Phase::Break };
                let won = self.knocks_out();
                if over {
                    self.kept = None;
                    self.ended = now;
                    self.at_the_cup = false;
                    if let (Some(cup), Some(won)) = (&mut self.cup, won) {
                        cup.played(won);
                    }
                }
                return;
            }
        }
        if !self.bowling() && self.innings.wickets > self.before.wickets {
            self.phase = Phase::NextBatter { since: now };
            return;
        }
        self.before = self.innings.clone();
        if self.bowling() {
            self.spell.next_field(&self.innings);
            if self.innings.new_over() {
                self.spell.stage = Stage::Choosing { since: now };
                self.spell.stand_across();
            } else {
                self.spell.take_mark();
            }
            self.wait(now);
        } else {
            self.delivery = self.innings.bowl();
            let (_, run) = run_up(self.delivery.bowler);
            self.release = now + PAUSE + f64::from(run);
        }
        // A player who steps is still where they stepped to.
        if self.batting != Batting::Camera || self.stance.hand != self.innings.hand() {
            self.stance = Stance::new(self.innings.hand());
        }
        self.step_to = self.stance;
        self.step_velocity = Vec2::ZERO;
        self.shot = None;
        self.told = None;
        self.played = None;
        self.eyes = Eyes::new();
        self.backlift = Backlift::Timed;
        self.calls.clear();
        self.run_pressed = None;
        self.held.clear();
        self.passing = None;
        self.heard = f32::NEG_INFINITY;
        self.phase = Phase::Ball;
    }

    pub fn input(&mut self, input: Input, now: f64) {
        let t = self.ball_time(now);
        match (&self.phase, input) {
            (Phase::Over, Input::Go) if self.sunk_in(now) => {
                self.again(now);
            }
            (Phase::Over, Input::Again) => self.again(now),
            (_, Input::Back) => {
                self.kept = self.standing(now).or(self.kept.take());
                self.anew = false;
                self.set_up();
                self.phase = Phase::Menu;
            }
            // From the paused card, too.
            (_, Input::Person(p)) => {
                if self.person != p {
                    self.person = p;
                    self.eyes = Eyes::new();
                }
            }
            (Phase::Menu, Input::Difficulty(d)) => self.difficulty = d,
            (Phase::Menu, Input::Batting(b)) => {
                self.batting = b;
                self.posed = false;
            }
            (Phase::Poses, Input::Posed) => {
                self.posed = true;
                self.next_ball(now);
            }
            (Phase::Menu, Input::Repose) => self.posed = false,
            (Phase::Ball | Phase::Replay { .. }, Input::Repose)
                if self.batting == Batting::Camera =>
            {
                // A ball not yet played is taken back, to be bowled again.
                if self.phase == Phase::Ball && self.played.is_none() {
                    self.innings = self.before.clone();
                }
                self.posed = false;
                self.phase = Phase::Poses;
            }
            (Phase::NextBatter { .. }, Input::Batter(batter)) => {
                let k = self.newest();
                let guard = self.innings.guard(k);
                self.innings.take_guard(k, Guard { batter, ..guard });
            }
            (_, Input::Hand(k, hand)) if self.may_name(k) => {
                let guard = self.innings.guard(k);
                self.name(k, Guard { hand, ..guard });
            }
            (&Phase::Toss { won, .. }, Input::BatFirst(bat)) if self.computer_bats().is_none() => {
                self.tossed(won, bat, now);
            }
            (&Phase::Toss { since, won }, Input::Go) if now - since >= WALKS_OUT => {
                self.tossed(won, self.computer_bats().unwrap_or(true), now);
            }
            (Phase::Openers { since }, Input::Go) if now - since >= WALKS_OUT => {
                self.open_the_batting(now);
            }
            (Phase::NextBatter { since }, Input::Go) if now - since >= WALKS_OUT => {
                self.before = self.innings.clone();
                self.next_ball(now);
            }
            (Phase::Menu, Input::Players(p)) => {
                self.players = p;
                if self.teams[0] == self.teams[1] {
                    self.teams[1] = self.teams[0].rival(self.seed);
                }
                self.set_up();
            }
            (Phase::Menu, Input::Side(build)) => {
                self.build = build;
                // And whoever stands behind the menu.
                for k in 0..self.innings.order().len() {
                    let guard = self.innings.guard(k);
                    self.innings.take_guard(k, Guard { build, ..guard });
                }
            }
            (Phase::Menu, Input::Nation(n)) => {
                // Picking the other player's side swaps the two over.
                if n == self.teams[1] {
                    self.teams[1] = self.teams[0];
                }
                self.teams[0] = n;
                self.set_up();
            }
            (Phase::Menu, Input::Rival(n))
                if self.players == Players::Two && n != self.teams[0] =>
            {
                self.teams[1] = n;
                self.set_up();
            }
            (Phase::Break, Input::Go) => self.begin(self.turn + 1, now),
            (Phase::Menu, Input::Overs(n)) if Format::OVERS.contains(&n) => {
                self.format.overs = n;
            }
            (Phase::Menu, Input::Running(on)) => self.format.running = on,
            (Phase::Menu, Input::Play(play)) => {
                self.play = play;
                self.set_up();
            }
            (Phase::Menu, Input::Bowler(k)) => self.spell.change(k),
            (Phase::Menu, Input::Arm(arm)) => self.spell.action.arm = arm,
            (Phase::Menu, Input::Around(around)) => self.spell.action.around = around,
            (Phase::Ball, _) if self.bowling() => self.bowl_input(input, now),
            (Phase::Menu, Input::New) if self.kept.is_some() && !self.anew => self.anew = true,
            (Phase::Menu, Input::Go | Input::New) => {
                let anew = std::mem::take(&mut self.anew);
                match self.kept.take().filter(|_| !anew) {
                    Some(kept) => self.resume(kept, now),
                    None => self.start(now),
                }
            }
            (Phase::Menu, Input::Lag(lag)) => self.lag = lag,
            (Phase::Calibrate { .. }, Input::Go) => self.practise(now, None),
            (Phase::Calibrate { .. }, Input::Tapped) => {
                if let Phase::Calibrate { taps, tapped, .. } = &mut self.phase
                    && !*tapped
                    && phone::timely(t)
                {
                    taps.push(t);
                    *tapped = true;
                }
            }
            (Phase::Practice { .. }, Input::Go) => self.next_ball(now),
            (Phase::Practice { .. }, Input::Swung { key, soft, how }) => {
                let again = self.swung.replace(now) == Some(now);
                self.try_out(key, soft, how, again);
            }
            (Phase::Replay { .. }, Input::Go) => self.next_ball(now),
            (Phase::Ball, Input::Nudge(x, z)) if self.played.is_none() => self.step_to.nudge(x, z),
            (Phase::Ball, Input::Stand(across, forward)) if self.played.is_none() => {
                self.step_to.stand(across, forward);
            }
            (Phase::Ball, Input::Run) => match self.running(now) {
                Some(r) if r.ready && r.call.runs(1 + i8::from(r.pressed)) => self.run(t),
                Some(_) => self.run_pressed = Some(t),
                None => {}
            },
            (Phase::Ball, Input::Shot { key, soft }) => {
                self.shoot(key, soft, Manner::FULL, t + self.ahead(), now);
            }
            (Phase::Ball, Input::Swung { key, soft, how }) if self.swung == Some(now) => {
                self.settle(key, soft, how);
            }
            (Phase::Ball, Input::Swung { key, soft, how }) if t > -0.3 && self.played.is_none() => {
                self.swung = Some(now);
                // The bat can't meet a ball that had gone by when the swing
                // was told of: it comes down after it.
                let told = self.ball_time(self.ticked);
                let mut shot = Shot {
                    key,
                    soft,
                    how,
                    pressed: t + self.ahead() - self.credit(),
                };
                let tolerance = self.innings.tolerance();
                let met = shot::meets_at(&self.delivery.flight, &self.stance, shot, tolerance);
                if met.is_none_or(|at| at < told) {
                    shot.pressed = shot.pressed.max(told);
                }
                self.told = Some(told);
                self.shoot(key, soft, how, shot.pressed, now);
            }
            _ => {}
        }
    }

    /// Whether whoever is `place` in the order is the player's to choose now.
    fn may_name(&self, place: usize) -> bool {
        match self.phase {
            Phase::Openers { .. } => place < 2,
            Phase::NextBatter { .. } => place == self.newest(),
            _ => false,
        }
    }

    fn name(&mut self, place: usize, guard: Guard) {
        self.innings.take_guard(place, guard);
        if let Phase::Openers { .. } = self.phase {
            let player = self.player() as usize;
            self.openers[player][place] = guard;
        }
    }

    /// The same, for a ball the player bowls.
    fn bowl_input(&mut self, input: Input, now: f64) {
        let t = self.ball_time(now);
        let may_aim = matches!(self.spell.stage, Stage::Mark | Stage::RunUp);
        match input {
            Input::Go | Input::Bowl if self.choosing() => {
                if let Stage::Choosing { since } = self.spell.stage
                    && now - since >= WALKS_OUT
                {
                    self.spell.take_mark();
                }
            }
            Input::Rebowl if self.may_rebowl() => {
                self.spell.stage = Stage::Choosing {
                    since: f64::NEG_INFINITY,
                };
            }
            Input::Aim(spot) if self.at_the_mark() => self.spell.move_to(spot),
            Input::Nudge(left, up) if may_aim => self.spell.aim(-left, up),
            Input::Grip(k) if may_aim => {
                self.spell.hold(k);
                if self.at_the_mark() {
                    self.change_field(now);
                }
            }
            Input::Bowler(k) if self.choosing() => {
                self.spell.change(k);
                self.innings.choose(self.spell.style());
                self.before = self.innings.clone();
                self.change_field(now);
            }
            Input::Arm(arm) if self.choosing() => {
                self.spell.action.arm = arm;
                self.spell.stand_across();
                self.change_field(now);
            }
            Input::Around(around) if self.at_the_mark() => {
                self.spell.action.around = around;
                self.change_field(now);
            }
            Input::Bowl if self.at_the_mark() => {
                // Not until they are across.
                let waits = self.spell.crosses_in();
                self.hold_off(now + f64::from(waits));
                let (_, run) = run_up(self.delivery.bowler);
                self.spell.come_in(waits + run + SETS_OFF - IN_PLACE);
            }
            Input::Bowl if self.spell.stage == Stage::RunUp => {
                if let Some(late) = Spell::press(t) {
                    self.let_go(Some(late));
                }
            }
            _ => {}
        }
    }

    /// Plays the phone's swing again as it turned out, from the same press,
    /// unless the ball is away or it would no longer hit.
    fn settle(&mut self, key: Key, soft: bool, how: Manner) {
        let (Some(was), Some(played)) = (self.shot, &self.played) else {
            return;
        };
        let told = self.ball_time(self.ticked);
        if played.bat.is_none_or(|at| told > at + STILL) {
            return;
        }
        let shot = Shot {
            key,
            soft: soft || key.nudges(self.stance.hand),
            how,
            pressed: was.pressed,
        };
        let mut innings = self.before.clone();
        let played = innings.play(&self.delivery, self.stance, Some(shot));
        if played.bat.is_some_and(|at| told <= at + STILL) {
            self.innings = innings;
            self.calls.clear();
            self.run_pressed = None;
            self.shot = Some(shot);
            self.played = Some(played);
        }
    }

    /// Plays a shot pressed at `t`, if the ball is there to play.
    fn shoot(&mut self, key: Key, soft: bool, how: Manner, t: f32, now: f64) {
        if self.played.is_some() || t <= -0.3 {
            return;
        }
        let shot = Shot {
            key,
            soft: soft || key.nudges(self.stance.hand),
            how,
            pressed: t,
        };
        self.shot = Some(shot);
        self.settled(Some(shot));
        let timed = self.hint(now).and_then(|h| h.pressed);
        self.learned |= self.by_hand && timed.is_some_and(|(_, good)| good);
    }

    /// Has the innings judge the ball, `shot` played at it if any. One that
    /// has struck the pads or stumps already goes on the way it was seen to.
    fn settled(&mut self, shot: Option<Shot>) {
        let mut played = self.innings.play(&self.delivery, self.stance, shot);
        if let Some(seen) = self.passing.take()
            && played.bat.is_none()
            && played.pads.is_some() == seen.pads.is_some()
        {
            played.path = seen.path;
        }
        self.played = Some(played);
    }

    /// Sets the batters off on a run, or one more, at `t`.
    fn run(&mut self, t: f32) {
        self.run_pressed = None;
        self.calls.push(t);
        if let Some(played) = &mut self.played {
            self.innings.call(played, &self.calls);
        }
    }

    /// Seconds since the bat met this ball, if it has.
    pub fn since_the_hit(&self, now: f64) -> Option<f32> {
        let since = self.ball_time(now) - self.played.as_ref()?.bat?;
        (since >= 0.0).then_some(since)
    }

    /// Whether there is a run to call: from the hit until the ball is caught,
    /// over the rope or back at the stumps.
    pub fn running(&self, now: f64) -> Option<Running> {
        if self.bowling() {
            return None;
        }
        let t = self.ball_time(now);
        let played = self.played.as_ref()?;
        let (hit, live) = (played.bat?, played.callable()?);
        let there = self.phase == Phase::Ball && self.format.running && (hit..live).contains(&t);
        there.then(|| {
            let last = played.legs.last();
            let ready = last.is_none_or(|l| t >= l.halfway());
            // One that may carry, be caught or reach the rope is run on till it
            // does: nothing is lost by it.
            let call = played.throw.map_or(Judgement::Yes, |throw| {
                running::judge(&throw, &played.legs, t)
            });
            // From the call: a second run sets off only at the end of the first.
            let going = self.calls.last().is_some_and(|at| t < at + YES_HEARD);
            Running {
                called: played.legs.len(),
                ready,
                call,
                says: if ready {
                    Some(call)
                } else {
                    going.then_some(Judgement::Yes)
                },
                pressed: self
                    .run_pressed
                    .is_some_and(|at| (at..=at + DOUBLE).contains(&t)),
            }
        })
    }

    /// The ball as it is seen to go: as it was played, or on its way past a
    /// batter who has not.
    pub fn seen(&self) -> Option<&Played> {
        self.played.as_ref().or(self.passing.as_ref())
    }

    /// Where the batter stood at `t` in this ball, and how the bat was held
    /// up.
    pub fn stood(&self, t: f32) -> (Stance, Backlift) {
        let i = self.held.partition_point(|&(at, ..)| at < t);
        let Some(&(at, stance, backlift)) = self.held.get(i).or(self.held.last()) else {
            return (self.stance, self.backlift);
        };
        let Some(&(from, was, held)) = i.checked_sub(1).and_then(|i| self.held.get(i)) else {
            return (stance, backlift);
        };
        if t >= at {
            return (stance, backlift);
        }
        let u = (t - from) / (at - from);
        let mix = |a: f32, b: f32| a + (b - a) * u;
        let between = Stance {
            across: mix(was.across, stance.across),
            forward: mix(was.forward, stance.forward),
            ..stance
        };
        let backlift = match (held, backlift) {
            (Backlift::Timed, Backlift::Timed) => Backlift::Timed,
            (a, b) => Backlift::Held(mix(a.at(from), b.at(at))),
        };
        (between, backlift)
    }

    /// Puts the bat in the player's hands, pulled this far up (0 to 1), or
    /// with `None` back in the batter's.
    pub fn pull(&mut self, lift: Option<f32>) {
        self.pulled = lift;
    }

    /// Moves the bat toward where it is held, `dt` seconds on.
    fn lift(&mut self, t: f32, dt: f32) {
        if self.shot.is_some() || (self.pulled.is_none() && self.backlift == Backlift::Timed) {
            return;
        }
        let timed = Backlift::Timed.at(t);
        let to = self.pulled.unwrap_or(timed);
        let most = dt / LIFT_TIME;
        let lift = self.backlift.at(t);
        let lift = lift + (to - lift).clamp(-most, most);
        self.backlift = if self.pulled.is_none() && lift == timed {
            Backlift::Timed
        } else {
            Backlift::Held(lift)
        };
    }

    /// Whether the batter is still most of a step from where they were sent: a
    /// key held down waits for it, to walk and not slide.
    pub fn stepping(&self) -> bool {
        if self.bowling() {
            return self.spell.moving();
        }
        let left = |to: f32, at: f32, step: f32| (to - at).abs() > 0.3 * step;
        left(self.step_to.across, self.stance.across, ACROSS_STEP)
            || left(self.step_to.forward, self.stance.forward, FORWARD_STEP)
    }

    /// A critically damped step keeps its velocity when an arrow repeats or
    /// reverses. The camera, bat and shot calculation share the same stance.
    fn step(&mut self, dt: f32) {
        const RATE: f32 = 18.0;
        let target = Vec2::new(self.step_to.across, self.step_to.forward);
        let offset = Vec2::new(self.stance.across, self.stance.forward) - target;
        let change = (self.step_velocity + RATE * offset) * dt;
        let decay = (-RATE * dt).exp();
        let pos = target + (offset + change) * decay;
        self.step_velocity = (self.step_velocity - RATE * change) * decay;
        self.stance.across = pos.x;
        self.stance.forward = pos.y;
    }

    /// `tick`, sending in the next batter as they are when one is out.
    #[cfg(test)]
    pub fn tick_on(&mut self, now: f64) {
        self.tick(now);
        self.past_the_cards(now);
    }

    /// `next_ball` for tests elsewhere.
    #[cfg(test)]
    pub fn next(&mut self) {
        self.next_ball(self.ticked);
    }

    /// Moves the game on to `now`, and says what was heard since.
    pub fn tick(&mut self, now: f64) -> Vec<Sound> {
        if self.at_the_mark() || self.choosing() {
            self.hold_off(now);
        }
        let t = self.ball_time(now);
        let dt = ((now - self.ticked) as f32).clamp(0.0, 0.1);
        self.ticked = now;
        self.lift(t, dt);
        match &self.phase {
            Phase::Ball => {
                if self.bowling() {
                    self.spell.tick(dt);
                    if !matches!(self.spell.stage, Stage::LetGo(_)) {
                        self.spell.stand(&mut self.delivery);
                    }
                    if matches!(self.spell.stage, Stage::Mark | Stage::Choosing { .. }) {
                        return Vec::new();
                    }
                    if self.spell.ran_on(t) {
                        self.let_go(None);
                    }
                } else if self.played.is_none() {
                    self.step(dt);
                    if t > self.unplayed_by() {
                        self.settled(None);
                    } else if self.passing.is_none() && t > 0.0 {
                        let flight = &self.delivery.flight;
                        let struck = umpire::hits_pads(flight, &self.stance, 0.0, t)
                            .or_else(|| umpire::hits_stumps(flight, 0.0).filter(|&at| at <= t));
                        if struck.is_some() {
                            let mut innings = self.innings.clone();
                            self.passing = Some(innings.play(&self.delivery, self.stance, None));
                        }
                    }
                }
                // The other batter's yes needs no call.
                if self.since_the_hit(now) >= Some(running::PROMPT)
                    && let Some(r) = self.running(now)
                    && r.ready
                    && r.call.runs(0)
                {
                    self.run(t);
                }
                self.held.push((t, self.stance, self.backlift));
                let sounds = self.sounds(t);
                // Until the ball is played nothing sounds, and a phone's
                // swing is told of after the bat has met it.
                if self.seen().is_some() {
                    self.heard = t;
                }
                // The result shows, then a replay of the big moments, then
                // the next ball.
                if let Some(p) = self.played.as_ref().filter(|p| {
                    t > p.dead
                        + BANNER
                        + if camera::signals(p) || worth_a_replay(p.outcome) {
                            SIGNAL
                        } else {
                            0.0
                        }
                }) {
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
            Phase::Calibrate { taps, balls, .. } => {
                let done = self.release + TAP_WAIT;
                if now >= done {
                    if let Some(lag) = phone::lag(taps) {
                        self.lag = Some(lag);
                        self.practise(now, Some(lag_words(lag)));
                    } else if *balls >= TAP_BALLS {
                        self.practise(now, None);
                    } else {
                        let (taps, balls) = (taps.clone(), balls + 1);
                        self.calibrate(done, taps, balls);
                    }
                }
                Vec::new()
            }
            Phase::Practice { until, .. } => {
                if now >= *until {
                    self.next_ball(now);
                } else if self.shot.is_some_and(|s| t - s.pressed > PRACTICE_SWING) {
                    self.shot = None;
                }
                Vec::new()
            }
            Phase::Menu
            | Phase::Toss { .. }
            | Phase::Openers { .. }
            | Phase::Poses
            | Phase::NextBatter { .. }
            | Phase::Break
            | Phase::Over => Vec::new(),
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
        let Some(p) = self.seen() else {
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
        if now(p.stumps) || now(p.run_out_at().map(|(at, _)| at)) {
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
        if now(Some(p.dead)) {
            match p.outcome {
                Outcome::Six => out.push(Sound::Boundary { six: true }),
                Outcome::Four => out.push(Sound::Boundary { six: false }),
                _ => {}
            }
        }
        out
    }

    /// How a match of more than one innings has come out, once it has.
    pub fn won(&self) -> Option<Won> {
        fixture::won(&self.turns, &self.done)
    }

    /// What the side to bat next will need, if that is known at this break.
    pub fn to_chase(&self) -> Option<u16> {
        fixture::chase(&self.turns, &self.done)
    }

    /// What `team` has made so far in the match.
    pub fn total(&self, team: Team) -> u16 {
        fixture::total(&self.turns, &self.done, team)
    }

    /// The innings that comes after this break.
    pub fn next_turn(&self) -> Option<Turn> {
        self.turns.get(self.turn + 1).copied()
    }

    /// The player of `team`, by name.
    pub fn called(&self, team: Team) -> &'static str {
        match (self.players, team) {
            (Players::One, Team::First) => "You",
            (Players::One, Team::Second) => "The computer",
            (Players::Two, Team::First) => "Player 1",
            (Players::Two, Team::Second) => "Player 2",
        }
    }

    /// How the game ended, naming the side that won.
    pub fn result(&self) -> String {
        if self.phase != Phase::Over {
            return String::new();
        }
        if let Some(won) = self.won() {
            let Some(team) = won.team() else {
                let [a, b] = self.teams.map(Nation::name);
                return format!("A tie! {a} and {b} both made {}", self.total(Team::First));
            };
            let by = match won {
                Won::Tie => String::new(),
                Won::Runs(_, n) => format!("{n} run{}", plural(n)),
                Won::Innings(_, n) => format!("an innings and {n} run{}", plural(n)),
                Won::Wickets(_, n) => {
                    let balls = self.innings.balls_left();
                    format!(
                        "{n} wicket{} with {balls} ball{} left",
                        plural(u16::from(n)),
                        plural(u16::from(balls))
                    )
                }
            };
            return format!(
                "{} win! {} won by {by}",
                self.side(team).name(),
                self.called(team)
            );
        }
        let i = &self.innings;
        let side = self.sides.batting.name();
        let ours = self.sides.fielding.name();
        let needed = i.needed().unwrap_or(0);
        let out = i.wickets >= i.format.wickets();
        match i.status() {
            Status::Won => format!("{side} win! {} off {} balls", i.runs, i.balls),
            Status::Lost if self.bowling() && out => {
                format!("{ours} win! {side} all out for {}", i.runs)
            }
            Status::Lost if self.bowling() => {
                format!("{ours} win! {side} made {}, {needed} short", i.runs)
            }
            Status::Lost if out => format!("All out for {}, {needed} short", i.runs),
            Status::Lost => {
                let target = i.target.unwrap_or(0);
                format!("{needed} short of {target}: out of balls")
            }
            Status::Batting | Status::Closed => String::new(),
        }
    }

    /// The innings as the scoreboard has it: a ball counts once its result
    /// is announced, not while it is still in play.
    pub fn scoreboard(&self, now: f64) -> &Innings {
        let announced = self
            .played
            .as_ref()
            .is_some_and(|p| self.ball_time(now) >= p.dead);
        if self.phase == Phase::Ball && !announced {
            &self.before
        } else {
            &self.innings
        }
    }

    /// The balls of the over in play, as the scoreboard has them. A new over
    /// starts with its first run-up, not as the last ball of the old one dies.
    pub fn this_over(&self, now: f64) -> &[Entry] {
        let start = self.before.balls / BALLS_PER_OVER * BALLS_PER_OVER;
        self.scoreboard(now).since(start)
    }

    /// The headline for the ball, once it is dead.
    pub fn banner(&self, now: f64) -> Option<String> {
        let p = self.played.as_ref()?;
        if self.ball_time(now) < p.dead && !matches!(self.phase, Phase::Replay { .. }) {
            return None;
        }
        let what = match (p.extra, p.outcome) {
            (Some(Extra::NoBall), Outcome::Dot) => return Some("No ball".to_owned()),
            (Some(Extra::Wide), _) => return Some("Wide".to_owned()),
            (Some(Extra::NoBall), _) => "No ball, ",
            (None, _) => "",
        };
        let result = match p.outcome {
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
        };
        Some(format!("{what}{result}"))
    }

    /// The one line along the bottom: who is bowling, then what came down,
    /// then what the bat did with it.
    pub fn caption(&self, now: f64) -> Option<String> {
        if let Phase::Calibrate { taps, .. } = &self.phase {
            return Some(format!(
                "Tap your phone in time with the ball leaving the bowler's hand · {} of {}",
                taps.len(),
                phone::TAPS
            ));
        }
        if let Phase::Practice { did, .. } = &self.phase {
            let ask = "Flick your phone and watch the batter";
            return Some(did.clone().unwrap_or_else(|| ask.to_owned()));
        }
        let replay = matches!(self.phase, Phase::Replay { .. });
        if !replay && self.phase != Phase::Ball {
            return None;
        }
        let t = self.ball_time(now);
        if let Some(p) = &self.played
            && let Some(s) = p.stroked
            // How it was bowled stays up while the ball the player bowled is live.
            && (replay || t >= if self.bowling() { p.dead } else { s.timing.swing.min(p.dead) })
        {
            let contact = match s.hit.map(|h| h.contact) {
                Some(Contact::Middled { quality }) => format!("middled {:.0}%", quality * 100.0),
                Some(Contact::Edged { outside: true }) => "outside edge".to_owned(),
                Some(Contact::Edged { outside: false }) => "inside edge".to_owned(),
                None => "beaten".to_owned(),
            };
            let soft = if s.soft { "soft " } else { "" };
            let hand = self.stance.hand;
            let name = match (self.shot.map(|s| s.key), s.stroke) {
                (Some(k), Stroke::OnDrive) if k.nudges(hand) => {
                    return Some(format!("Nudge, {contact}"));
                }
                (Some(k), Stroke::SquareCut) if k.goes_over(hand) => "Cut over the top",
                _ => s.stroke.name(),
            };
            return Some(format!("{soft}{name}, {contact}"));
        }
        if let Some(next) = self.coaching() {
            let words = match next {
                Coach::Drag if self.touch => "Hold and drag down",
                Coach::Drag => "Hold the mouse button and drag down",
                Coach::LetGo => "Let go on the green",
                Coach::Flick if self.touch => "Flick up on the green",
                Coach::Flick => "Flick the mouse up on the green",
                Coach::Swing => "Flick the phone on the green",
            };
            return Some(words.to_owned());
        }
        let d = &self.delivery;
        if self.bowling() {
            let grip = self.spell.grip().name;
            // Before that, the buttons to choose them say it all.
            let Stage::LetGo(late) = self.spell.stage else {
                return None;
            };
            let how = spell::timing_words(late, self.difficulty.release_window());
            let ball = d.length.name().to_lowercase();
            return Some(format!("{grip}, {ball}, {:.0} km/h · {how}", d.kmh));
        }
        if replay || t >= 0.0 {
            return Some(format!("{}, {:.0} km/h", d.length.name(), d.kmh));
        }
        Some(match self.whose() {
            "" => d.style.name.to_owned(),
            turn => format!("{turn} · {}", d.style.name),
        })
    }

    /// Whose turn it is, in a two-player match.
    fn whose(&self) -> &'static str {
        match self.players {
            Players::One => "",
            Players::Two => self.called(self.player()),
        }
    }

    /// The caption for a player reading the scoreboard, which already names
    /// the bowler.
    pub fn caption_by_board(&self, now: f64) -> Option<String> {
        if !self.bowling()
            && self.phase == Phase::Ball
            && self.ball_time(now) < 0.0
            && self.coaching().is_none()
        {
            return Some(self.whose().to_owned());
        }
        self.caption(now)
    }

    /// Says how long a phone's word takes to come. The slider must not jump,
    /// so a ball under way keeps to what it began with.
    pub fn hears_after(&mut self, word: f32) {
        if self.phase != Phase::Ball {
            self.word = word.clamp(0.0, MOST_WAIT);
        }
    }

    /// How far ahead of the ball the timing slider runs.
    fn ahead(&self) -> f32 {
        match self.batting {
            Batting::Phone => PHONE_SWING + self.word,
            _ => 0.0,
        }
    }

    /// How much sooner than it was made a phone's swing is judged, for the
    /// player's lag: later, for one who acts early.
    fn credit(&self) -> f32 {
        match self.batting {
            Batting::Phone => self.lag.unwrap_or(0.0).min(CREDIT_MOST),
            _ => 0.0,
        }
    }

    /// How much sooner the timing slider asks for a swing, for the lag that
    /// judging can't allow for.
    fn sooner(&self) -> f32 {
        match self.batting {
            Batting::Phone => (self.lag.unwrap_or(0.0) - self.credit()).clamp(0.0, MOST_SOONER),
            _ => 0.0,
        }
    }

    /// The timing slider, for the whole of a ball.
    pub fn hint(&self, now: f64) -> Option<Hint> {
        if self.phase != Phase::Ball {
            return None;
        }
        if self.bowling() {
            let scale = CENTRE / LEAD_IN;
            let at = |t: f32| (CENTRE + (t + GREEN) * scale).clamp(0.0, 1.0);
            let window = self.difficulty.release_window();
            return Some(Hint {
                marker: at(self.ball_time(now)),
                early: window * scale,
                late: window * scale,
                pressed: match self.spell.stage {
                    Stage::LetGo(Some(late)) => Some((at(late - GREEN), late.abs() <= window)),
                    _ => None,
                },
            });
        }
        let (ideal, stroke) = shot::ideal(&self.delivery.flight, &self.stance)?;
        // The top `LEAD_IN` before the ideal moment, the centre line on it.
        let scale = CENTRE / LEAD_IN;
        let at = |s: f32| (CENTRE + (s - ideal) * scale).clamp(0.0, 1.0);
        let early = self.innings.tolerance().window;
        let late = shot::late_window(&self.delivery.flight, &self.stance, stroke, early);
        Some(Hint {
            marker: at(self.ball_time(now) + self.ahead() + self.sooner()),
            early: early * scale,
            late: late * scale,
            pressed: self.shot.map(|s| {
                let off = s.pressed - ideal;
                (at(s.pressed), -early <= off && off <= late)
            }),
        })
    }

    /// What to do next, for a batter still learning to pull or push.
    pub fn coaching(&self) -> Option<Coach> {
        if self.bowling()
            || !self.by_hand
            || self.learned
            || self.phase != Phase::Ball
            || self.played.is_some()
        {
            return None;
        }
        match self.batting {
            Batting::Click | Batting::Camera => None,
            Batting::Pull if self.pulled? < pull::ARMED => Some(Coach::Drag),
            Batting::Pull => Some(Coach::LetGo),
            Batting::Push => Some(Coach::Flick),
            Batting::Phone => Some(Coach::Swing),
        }
    }

    /// The shot played, and the stroke it became: in practice, the plain
    /// one it asks for.
    pub fn stroke(&self) -> Option<(Shot, Stroke)> {
        if let Phase::Practice { .. } = self.phase {
            return self.shot.map(|s| (s, s.key.plain(self.stance.hand)));
        }
        let stroke = self.played.as_ref()?.stroked?.stroke;
        Some((self.shot?, stroke))
    }
}

/// What the player is told of the `lag` found.
fn lag_words(lag: f32) -> String {
    let ms = (lag * 1000.0).round();
    if ms.abs() < 10.0 {
        "You're right on time".to_owned()
    } else if ms > 0.0 {
        format!("You're {ms:.0} ms late: allowed for")
    } else {
        format!("You're {:.0} ms early: allowed for", -ms)
    }
}

fn plural(n: u16) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// Boundaries and wickets: caught, LBW, bowled.
fn worth_a_replay(outcome: Outcome) -> bool {
    matches!(outcome, Outcome::Four | Outcome::Six | Outcome::Out(_))
}

/// How flat a swing must be to be a flat bat's.
const LEVEL: f32 = 0.5;

fn bat_words(level: bool) -> &'static str {
    if level { "flat bat" } else { "straight bat" }
}

/// How `shot` was swung, in words, if a phone swung it.
fn swing_words(shot: Shot, hand: Hand) -> Option<String> {
    let flat = shot.how.flat?;
    let way = match (f32::from(shot.key.left()?) * hand.side()) as i32 {
        35.. => "to leg",
        ..=-61 => "square on the off side",
        -60..=-16 => "through the off side",
        _ => "down the line",
    };
    let mut you = format!("{}, {way}", bat_words(flat > LEVEL));
    if shot.soft {
        you.push_str(", soft");
    } else if shot.how.power > 1.0 {
        you.push_str(", too hard");
    } else {
        you.push_str(&format!(", {:.0}% power", shot.how.power * 100.0));
    }
    match shot.how.face.to_degrees() {
        f if f > 5.0 => you.push_str(", face closed"),
        f if f < -5.0 => you.push_str(", face open"),
        _ => {}
    }
    Some(you)
}

#[cfg(test)]
mod tests {
    use game::fielding::Fielder;
    use game::stance::FORWARD_RANGE;

    use super::*;

    /// A ball the field stops, hit and ready to be run on, and when it was hit.
    fn hit_into_the_field(seed: u64) -> Option<(Session, f64)> {
        let mut s = Session::new(seed);
        s.open(0.0);
        let (at, _) = game::shot::ideal(&s.delivery.flight, &s.stance)?;
        let now = s.release + f64::from(at) + 0.05;
        s.tick(now);
        let soft = false;
        s.input(
            Input::Shot {
                key: Key::Any,
                soft,
            },
            now,
        );
        let played = s.played.as_ref()?;
        let hit = s.release + f64::from(played.bat?);
        (played.throw?.arrives > played.bat? + 3.8).then_some((s, hit))
    }

    fn double(s: &mut Session, now: f64) {
        s.input(Input::Run, now);
        s.input(Input::Run, now + 0.05);
    }

    #[test]
    fn one_press_runs_on_a_wait_and_only_two_quick_ones_on_a_no() {
        let mut said = [0; 2];
        for seed in 0..120 {
            let Some((s, hit)) = hit_into_the_field(seed) else {
                continue;
            };
            let mut now = hit;
            while let Some(r) = s.running(now) {
                now += 0.1;
                let i = match r.call {
                    Judgement::Yes => continue,
                    Judgement::Wait => 0,
                    Judgement::No => 1,
                };
                let legs = |gap: Option<f64>| {
                    let mut s = s.clone();
                    s.input(Input::Run, now - 0.1);
                    if let Some(gap) = gap {
                        s.input(Input::Run, now - 0.1 + gap);
                    }
                    s.played.unwrap().legs.len()
                };
                let once = usize::from(r.call == Judgement::Wait);
                assert_eq!(legs(None), once, "{seed}");
                if s.running(now).is_some() {
                    assert_eq!(legs(Some(0.1)), 1, "{seed}");
                    said[i] += 1;
                }
                let slowly = s
                    .running(now + 0.5)
                    .is_some_and(|r| r.call == Judgement::No);
                if r.call == Judgement::No && slowly {
                    assert_eq!(legs(Some(0.6)), 0, "{seed}");
                }
            }
        }
        assert!(said.iter().all(|&n| n > 10), "{said:?}");
    }

    #[test]
    fn a_ball_that_may_reach_the_rope_is_run_on_without_a_call() {
        let mut ropes = 0;
        for seed in 0..120 {
            let mut s = Session::new(seed);
            s.open(0.0);
            let Some((at, _)) = game::shot::ideal(&s.delivery.flight, &s.stance) else {
                continue;
            };
            let mut now = s.release + f64::from(at);
            s.tick(now);
            let (key, soft) = (Key::Any, false);
            s.input(Input::Shot { key, soft }, now);
            let Some(p) = s.played.clone() else { continue };
            let (None, Some(hit), Some(live)) = (p.throw, p.bat, p.live) else {
                continue;
            };
            while s.ball_time(now) < live {
                now += 1.0 / 60.0;
                s.tick(now);
                if let Some(r) = s.running(now) {
                    assert_ne!(r.says, Some(Judgement::Wait), "{seed}");
                }
            }
            let after = s.played.as_ref().unwrap();
            assert_eq!(after.outcome, p.outcome, "{seed}: they run for nothing");
            if live > hit + running::PROMPT + 0.1 {
                assert!(!after.legs.is_empty(), "{seed}: stood and waited");
            }
            ropes += usize::from(matches!(p.outcome, Outcome::Four | Outcome::Six));
        }
        assert!(ropes > 10, "{ropes}");
    }

    #[test]
    fn a_run_is_scored_only_if_called_and_only_once_the_ball_is_dead() {
        let mut tried = 0;
        for seed in 0..120 {
            let Some((s, hit)) = hit_into_the_field(seed) else {
                continue;
            };
            tried += 1;
            for calls in [0, 1] {
                let mut s = s.clone();
                // Not ticked, so that nobody goes by themselves.
                assert_eq!(
                    s.running(hit - 0.01),
                    None,
                    "nothing to run on before it is hit"
                );
                for _ in 0..calls {
                    double(&mut s, hit + 0.3);
                    // Called again at once, before they have crossed.
                    double(&mut s, hit + 0.5);
                }
                let dead = s.release + f64::from(s.played.as_ref().unwrap().dead);
                assert_eq!(s.scoreboard(dead - 0.05).runs, 0, "seed {seed}");
                assert_eq!(s.scoreboard(dead + 0.05).runs, calls, "seed {seed}");
                // Too late.
                assert_eq!(s.running(dead), None);
                s.input(Input::Run, dead + 0.1);
                assert_eq!(s.phase, Phase::Ball);
                assert_eq!(s.scoreboard(dead + 0.2).runs, calls);
            }
        }
        assert!(tried > 5, "{tried}");
    }

    #[test]
    fn running_until_the_throw_beats_them_is_out_with_the_runs_before_it() {
        let (mut outs, mut tried) = (0, 0);
        for seed in 0..720 {
            let Some((mut s, hit)) = hit_into_the_field(seed) else {
                continue;
            };
            for i in 0..200 {
                let now = hit + 0.3 + f64::from(i) * 0.1;
                if s.running(now).is_some_and(|r| r.call != Judgement::No) {
                    double(&mut s, now);
                }
            }
            tried += 1;
            let p = s.played.clone().unwrap();
            let dead = s.release + f64::from(p.dead);
            let board = s.scoreboard(dead + 0.05);
            assert_eq!(board.runs, p.outcome.runs());
            if let Outcome::Out(Dismissal::RunOut { runs }) = p.outcome {
                outs += 1;
                assert_eq!(usize::from(runs) + 1, p.legs.len());
                assert_eq!(board.wickets, 1);
            }
        }
        // Pushing every ball as far as they will go is a risk, not a certainty.
        println!("run out {outs} of {tried} pushed");
        assert!(outs > 2 && outs * 2 < tried, "{outs} of {tried}");
    }

    #[test]
    fn the_other_batter_s_yes_is_heard_for_a_moment_as_each_run_is_called() {
        let mut heard = 0;
        for seed in 0..24 {
            let Some((mut s, mut now)) = hit_into_the_field(seed) else {
                continue;
            };
            let (mut called, mut since) = (0, 0.0);
            while let Some(r) = s.running(now) {
                if r.called > called {
                    (called, since) = (r.called, now);
                }
                if r.ready {
                    assert_eq!(r.says, Some(r.call));
                } else if now - since > f64::from(YES_HEARD) + 0.05 {
                    assert_eq!(r.says, None, "seed {seed}, run {called}");
                } else if now - since < f64::from(YES_HEARD) - 0.05 {
                    assert_eq!(r.says, Some(Judgement::Yes), "seed {seed}");
                    heard = heard.max(called);
                }
                now += 0.05;
                s.tick(now);
            }
        }
        assert!(heard >= 2, "never a second run");
    }

    #[test]
    fn a_yes_needs_no_call_and_a_no_goes_only_if_insisted_on() {
        let (mut went, mut refusals, mut run_out) = (0, 0, 0);
        for seed in 0..120 {
            let Some((mut s, hit)) = hit_into_the_field(seed) else {
                continue;
            };
            let dead = |s: &Session| s.release + f64::from(s.played.as_ref().unwrap().dead);
            let mut now = hit;
            while now < dead(&s) {
                s.tick(now);
                if let Some(r) = s.running(now)
                    && r.call == Judgement::No
                    && r.ready
                {
                    let legs = s.played.as_ref().unwrap().legs.clone();
                    let mut insists = s.clone();
                    insists.input(Input::Run, now);
                    assert_eq!(insists.played.as_ref().unwrap().legs, legs, "{seed}: went");
                    insists.input(Input::Run, now);
                    let p = insists.played.unwrap();
                    run_out += usize::from(matches!(p.outcome, Outcome::Out(_)));
                    refusals += 1;
                }
                now += 1.0 / 60.0;
            }
            let p = s.played.as_ref().unwrap();
            assert!(
                !matches!(p.outcome, Outcome::Out(_)),
                "{seed}: sent to be run out"
            );
            went += p.outcome.runs();
        }
        assert!(went > 10 && refusals > 10, "{went} {refusals}");
        assert!(run_out > 10, "{run_out} of {refusals}");
    }

    #[test]
    fn steps_ease_into_position_and_stop_when_a_shot_is_played() {
        let mut s = Session::new(3);
        s.open(0.0);
        s.input(Input::Nudge(1, 1), 0.0);
        let target = s.step_to;
        assert_eq!(s.stance, Stance::default());
        s.tick(0.04);
        assert!(s.stance.across > 0.0 && s.stance.across < target.across);
        assert!(s.stance.forward > 0.0 && s.stance.forward < target.forward);

        let mut slower = s.clone();
        slower.tick(0.12);
        for frame in 5..=12 {
            s.tick(f64::from(frame) / 100.0);
        }
        assert!(s.stance.feet().abs_diff_eq(slower.stance.feet(), 1e-6));
        for frame in 13..=100 {
            s.tick(f64::from(frame) / 100.0);
        }
        assert!(s.stance.feet().abs_diff_eq(target.feet(), 1e-6));

        s.tick(s.release);
        s.input(Input::Nudge(-1, -1), s.release);
        s.tick(s.release + 0.04);
        let planted = s.stance;
        assert!(planted.across < target.across && planted.forward < target.forward);
        s.input(
            Input::Shot {
                key: Key::Any,
                soft: false,
            },
            s.release + 0.04,
        );
        s.tick(s.release + 0.12);
        assert_eq!(s.played.as_ref().unwrap().stance, planted);
        assert_eq!(s.stance, planted);
        // Out or not, what is next is a ball.
        s.before = s.innings.clone();
        s.next_ball(s.release + 1.0);
        s.tick(s.release);
        assert_eq!(s.stance, Stance::default());
    }

    #[test]
    fn a_ball_left_alone_runs_from_run_up_to_the_next_ball() {
        let mut s = Session::new(3);
        s.open(0.0);
        assert_eq!(s.phase, Phase::Ball);
        let first = s.delivery.clone();
        let mut now = 0.0;
        while s.phase != Phase::Over && (s.phase != Phase::Ball || s.delivery == first) {
            now += 1.0 / 60.0;
            s.tick_on(now);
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
            s.open(0.0);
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
            let out = matches!(outcome, Some(Outcome::Out(_)));
            assert_eq!(
                matches!(s.phase, Phase::NextBatter { .. }),
                out,
                "seed {seed}"
            );
            assert!(out || s.phase == Phase::Ball, "seed {seed}");
        }
        assert!(replayed > 0 && not > 0, "{replayed} replayed, {not} not");
    }

    #[test]
    fn the_caption_names_the_bowler_then_the_ball_then_the_shot() {
        let mut s = Session::new(7);
        assert_eq!(s.caption(0.0), None, "nothing in the menu");
        s.open(0.0);
        let bowler = s.delivery.style.name;
        assert_eq!(s.caption(0.0).as_deref(), Some(bowler));

        let ball = s.caption(s.release + 0.01).unwrap();
        assert!(ball.ends_with(" km/h"), "{ball}");

        let (ideal, _) = shot::ideal(&s.delivery.flight, &s.stance).unwrap();
        let key = Key::Any;
        s.input(
            Input::Shot { key, soft: false },
            s.release + f64::from(ideal),
        );
        let dead = s.release + f64::from(s.played.as_ref().unwrap().dead);
        let (_, stroke) = s.stroke().unwrap();
        let shot = s.caption(dead).unwrap();
        assert!(shot.starts_with(&format!("{}, ", stroke.name())), "{shot}");

        let mut now = dead;
        while s.played.is_some() {
            now += 0.05;
            s.tick_on(now);
        }
        assert_eq!(s.caption(now).as_deref(), Some(s.delivery.style.name));
    }

    #[test]
    fn two_players_are_told_whose_turn_it_is() {
        let mut s = Session::new(7);
        s.input(Input::Players(Players::Two), 0.0);
        s.open(0.0);
        assert!(s.caption(0.0).unwrap().starts_with("Player 1 · "));
    }

    #[test]
    fn a_boundary_is_felt_once_as_its_banner_shows_and_nothing_else_is() {
        let (mut sixes, mut fours, mut others) = (0, 0, 0);
        for seed in 0..80 {
            let mut s = Session::new(seed);
            s.open(0.0);
            let Some((ideal, _)) = shot::ideal(&s.delivery.flight, &s.stance) else {
                continue;
            };
            let off = (seed % 5) as f32 * 0.03;
            let key = Key::Any;
            let mut now = s.release + f64::from(ideal - off);
            s.input(Input::Shot { key, soft: false }, now);
            let outcome = s.played.as_ref().unwrap().outcome;
            let first = s.delivery.clone();
            let mut felt = Vec::new();
            while s.phase == Phase::Ball && s.delivery == first {
                now += 1.0 / 60.0;
                for sound in s.tick(now) {
                    if let Sound::Boundary { six } = sound {
                        assert!(s.banner(now).is_some(), "with the banner");
                        felt.push(six);
                    }
                }
            }
            let want = match outcome {
                Outcome::Six => vec![true],
                Outcome::Four => vec![false],
                _ => vec![],
            };
            assert_eq!(felt, want, "seed {seed}: {outcome:?}");
            match outcome {
                Outcome::Six => sixes += 1,
                Outcome::Four => fours += 1,
                _ => others += 1,
            }
        }
        assert!(sixes > 0 && fours > 0 && others > 0);
    }

    #[test]
    fn the_scoreboard_waits_for_the_result_to_be_announced() {
        let (mut scored, mut out) = (0, 0);
        for seed in 0..60 {
            let mut s = Session::new(seed);
            s.open(0.0);
            let mut now = s.release + 0.5;
            // Every third ball is left alone.
            if seed % 3 != 0 {
                let (ideal, _) = shot::ideal(&s.delivery.flight, &s.stance).unwrap();
                now = s.release + f64::from(ideal);
                let key = Key::Any;
                s.input(Input::Shot { key, soft: false }, now);
            }
            while s.phase == Phase::Ball && s.innings.balls < 2 && s.banner(now).is_none() {
                let board = s.scoreboard(now);
                assert_eq!((board.runs, board.wickets, board.balls), (0, 0, 0));
                now += 1.0 / 60.0;
                s.tick(now);
            }
            let board = s.scoreboard(now);
            assert_eq!(board.balls, 1, "seed {seed}: counted with the banner");
            assert_eq!(board.runs, s.innings.runs);
            assert_eq!(board.wickets, s.innings.wickets);
            scored += u32::from(board.runs > 0);
            out += u32::from(board.wickets > 0);
        }
        assert!(scored > 0 && out > 0, "{scored} scored, {out} out");
    }

    #[test]
    fn a_press_after_the_ball_has_struck_is_judged_as_ever_and_moves_nothing() {
        let mut late = 0;
        for seed in 0..300 {
            let mut s = Session::new(seed);
            s.open(0.0);
            let mut now = s.release;
            while s.played.is_none() && s.passing.is_none() {
                now += 1.0 / 60.0;
                s.tick(now);
            }
            let Some(seen) = s.passing.clone() else {
                continue;
            };
            let left = s.innings.clone().play(&s.delivery, s.stance, None);
            assert_eq!(seen, left, "{seed}: as it will be if left alone");
            now += 1.0 / 60.0;
            let shot = Shot {
                key: Key::Right,
                soft: false,
                how: Manner::FULL,
                pressed: s.ball_time(now),
            };
            let judged = s.innings.clone().play(&s.delivery, s.stance, Some(shot));
            let (key, soft) = (shot.key, shot.soft);
            s.input(Input::Shot { key, soft }, now);
            let played = s.played.expect("a press still counts");
            assert_eq!(played.outcome, judged.outcome, "{seed}");
            assert_eq!(played.bat, None, "{seed}: too late to hit");
            assert_eq!(played.path, seen.path, "{seed}: the ball goes on");
            late += 1;
        }
        assert!(late > 5, "{late}");
    }

    #[test]
    fn go_skips_the_replay() {
        let mut s = Session::new(0);
        s.open(0.0);
        s.played = Some(s.innings.play(&s.delivery, s.stance, None));
        s.phase = Phase::Replay {
            start: 10.0,
            cuts: camera::cuts(s.played.as_ref().unwrap()),
        };
        s.input(Input::Go, 10.5);
        assert!(matches!(
            s.phase,
            Phase::Ball | Phase::NextBatter { .. } | Phase::Over
        ));
    }

    #[test]
    fn a_shot_is_played_once_and_only_after_the_run_up() {
        let mut s = Session::new(5);
        s.open(0.0);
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
    fn a_phone_swing_meets_the_ball_only_after_it_is_told_of() {
        // What the phone's word usually takes, the seconds from the start of
        // a swing until it is told of, and whether it hits: next to the
        // game, then swung late but in time, then far off, then after a hitch.
        for (word, delay, late, hits) in [
            (0.0, 0.05, 0.0, true),
            (0.0, 0.15, 0.0, true),
            (0.0, 0.12, 0.07, true),
            (0.1, 0.25, 0.0, true),
            (0.2, 0.35, 0.0, true),
            (0.0, 0.5, 0.0, false),
        ] {
            let mut s = Session::new(7);
            s.hears_after(word);
            s.input(Input::Batting(Batting::Phone), 0.0);
            s.input(Input::Lag(Some(0.0)), 0.0);
            s.open(0.0);
            s.open(0.0);
            let (ideal, _) = shot::ideal(&s.delivery.flight, &s.stance).unwrap();
            let start = ideal - s.ahead() + late;
            let mut now = s.release;
            while s.ball_time(now) < start + delay {
                now += 1.0 / 60.0;
                s.tick(now);
            }
            let swung = Input::Swung {
                key: Key::Straight,
                soft: false,
                how: Manner::FULL,
            };
            s.input(swung, s.release + f64::from(start));
            let hit = s.played.as_ref().and_then(|p| p.bat);
            assert_eq!(hit.is_some(), hits, "told of after {delay}");
            if let Some(hit) = hit {
                assert!(hit > s.ball_time(now), "the bat is seen to come down");
            }
        }
    }

    /// A game batted with a phone by a player whose lag is `lag`, its first
    /// ball under way.
    fn lagging(seed: u64, lag: f32) -> Session {
        let mut s = Session::new(seed);
        s.input(Input::Batting(Batting::Phone), 0.0);
        s.input(Input::Lag(Some(lag)), 0.0);
        s.open(0.0);
        s.open(0.0);
        s
    }

    #[test]
    fn a_player_with_a_lag_is_judged_on_time() {
        // Seconds of lag. All of them swing as the slider reaches its
        // centre, as they see it, and so that much later than it does.
        for lag in [-0.05, 0.0, 0.04, 0.07, 0.15] {
            for seed in 0..20 {
                let mut s = lagging(seed, lag);
                let (ideal, _) = shot::ideal(&s.delivery.flight, &s.stance).unwrap();
                let mut now = s.release;
                while s.hint(now).unwrap().marker < CENTRE {
                    now += 0.001;
                }
                let start = now + f64::from(lag);
                // Told of 0.12 s on.
                while now < start + 0.12 {
                    now += 1.0 / 60.0;
                    s.tick(now);
                }
                let swung = Input::Swung {
                    key: Key::Any,
                    soft: false,
                    how: Manner::FULL,
                };
                s.input(swung, start);
                let off = s.shot.unwrap().pressed - ideal;
                assert!(off.abs() < 0.01, "lag {lag} seed {seed}: {off} s off");
                if let Some(bat) = s.played.as_ref().unwrap().bat {
                    // Contact is at a sample of the flight, the one before.
                    let gone = s.ball_time(now) - bat;
                    assert!(gone <= game::ball::DT, "lag {lag}: {gone} s gone");
                }
            }
        }
    }

    /// Plays through calibration, tapping `late(ball)` seconds after each
    /// release, if at all.
    fn calibrated(late: impl Fn(u8) -> Option<f64>) -> (Session, u8) {
        let mut s = Session::new(5);
        s.input(Input::Batting(Batting::Phone), 0.0);
        s.open(0.0);
        let (mut now, mut last) = (0.0, 0);
        while let Phase::Calibrate { balls, .. } = s.phase {
            now += 1.0 / 60.0;
            if balls != last && now > s.release + 0.6 {
                last = balls;
                if let Some(late) = late(balls) {
                    let at = s.release + late;
                    s.input(Input::Tapped, at);
                    s.input(Input::Tapped, at + 0.1);
                }
            }
            s.tick(now);
        }
        assert!(matches!(s.phase, Phase::Practice { .. }));
        (s, last)
    }

    #[test]
    fn tapping_to_the_release_finds_the_lag() {
        let (s, balls) = calibrated(|_| Some(0.06));
        assert_eq!(balls, 5);
        assert!((s.lag.unwrap() - 0.06).abs() < 1e-3, "{:?}", s.lag);
        assert_eq!(s.caption(0.0).unwrap(), "You're 60 ms late: allowed for");
        // A ball missed, and one tapped to far too late, are bowled again.
        let (s, balls) = calibrated(|b| match b {
            2 => None,
            3 => Some(0.58),
            _ => Some(-0.03),
        });
        assert_eq!(balls, 7);
        assert!((s.lag.unwrap() + 0.03).abs() < 1e-3, "{:?}", s.lag);
        let (s, balls) = calibrated(|_| None);
        assert_eq!((s.lag, balls), (None, TAP_BALLS));
    }

    #[test]
    fn balls_tapped_to_are_no_part_of_the_match() {
        let (mut s, _) = calibrated(|_| Some(0.0));
        s.input(Input::Go, 100.0);
        let known = lagging(5, 0.0);
        assert_eq!(s.phase, Phase::Ball);
        assert_eq!(s.delivery, known.delivery);
        assert_eq!((s.innings.balls, s.innings.runs), (0, 0));
    }

    #[test]
    fn calibrating_can_be_skipped_and_is_not_asked_of_a_mouse() {
        let mut s = Session::new(5);
        s.input(Input::Batting(Batting::Phone), 0.0);
        s.open(0.0);
        assert!(matches!(s.phase, Phase::Calibrate { .. }));
        s.input(Input::Go, 1.0);
        assert!(matches!(s.phase, Phase::Practice { .. }) && s.lag.is_none());
        let mut s = Session::new(5);
        s.open(0.0);
        assert_eq!(s.phase, Phase::Ball);
    }

    #[test]
    fn a_phone_swing_settles_until_the_ball_is_away() {
        for (delay, lofts) in [(0.2, true), (0.5, false)] {
            let mut s = Session::new(4);
            s.input(Input::Batting(Batting::Phone), 0.0);
            s.input(Input::Lag(Some(0.0)), 0.0);
            s.open(0.0);
            s.open(0.0);
            let (ideal, _) = shot::ideal(&s.delivery.flight, &s.stance).unwrap();
            let start = ideal - s.ahead();
            let swung = |long| Input::Swung {
                key: Key::Toward { left: 0, long },
                soft: false,
                how: Manner::FULL,
            };
            let at = s.release + f64::from(start);
            let mut now = s.release;
            for (wait, long) in [(0.12, false), (delay, true)] {
                while s.ball_time(now) < start + wait {
                    now += 1.0 / 60.0;
                    s.tick(now);
                }
                s.input(swung(long), at);
            }
            let hand = s.stance.hand;
            assert_eq!(s.shot.unwrap().key.lofts(hand), lofts, "after {delay}");
            assert!(s.played.as_ref().unwrap().bat.is_some());
            assert_eq!(s.innings.balls, 1, "one ball, however often told");
        }
    }

    #[test]
    fn a_phone_batter_practises_for_twenty_seconds_before_the_first_ball() {
        let mut s = Session::new(5);
        s.input(Input::Batting(Batting::Phone), 0.0);
        s.input(Input::Lag(Some(0.0)), 0.0);
        s.open(0.0);
        let swung = Input::Swung {
            key: Key::Toward {
                left: 90,
                long: true,
            },
            soft: false,
            how: Manner {
                flat: Some(0.9),
                ..Manner::FULL
            },
        };
        let mut now = 0.0;
        let mut swings = 0;
        while now < PRACTICE - 0.1 {
            now += 1.0 / 60.0;
            s.tick(now);
            assert!(matches!(s.phase, Phase::Practice { .. }), "{now}");
            // Told of late, as a phone's are.
            if now > f64::from(swings) * 4.0 + 2.0 && swings < 3 {
                swings += 1;
                s.input(swung, now - 0.2);
                let (shot, stroke) = s.stroke().expect("the batter swings");
                assert_eq!(stroke, Stroke::Pull);
                assert!((s.ball_time(now) - shot.pressed).abs() < 0.02, "from now");
                assert_eq!(s.told, Some(shot.pressed), "at once");
            }
        }
        assert_eq!(
            s.caption(now).unwrap(),
            "Pull: flat bat, to leg, 100% power"
        );
        assert!(s.stroke().is_none(), "back in the stance");
        assert_eq!(s.innings.balls, 0);
        s.tick(PRACTICE + 0.1);
        assert_eq!(s.phase, Phase::Ball);
        assert!(s.shot.is_none() && s.ball_time(PRACTICE + 0.1) < 0.0);
    }

    /// A game played to a camera, its poses copied, and the clock.
    fn on_camera(players: Players) -> (Session, f64) {
        let mut s = Session::new(5);
        s.input(Input::Batting(Batting::Camera), 0.0);
        s.input(Input::Players(players), 0.0);
        s.open(0.0);
        assert_eq!(s.phase, Phase::Poses);
        s.tick(5.0);
        s.input(Input::Go, 5.0);
        assert_eq!(s.phase, Phase::Poses, "nobody bowls until they are copied");
        s.input(Input::Posed, 6.0);
        assert_eq!(s.phase, Phase::Ball);
        s.tick(6.0);
        (s, 6.0)
    }

    #[test]
    fn the_batter_goes_where_the_player_steps_and_stays_there() {
        let (mut s, mut now) = on_camera(Players::One);
        while s.innings.balls < 2 && s.innings.wickets == 0 {
            now += 0.02;
            s.input(Input::Stand(0.3, 9.0), now);
            s.tick(now);
        }
        assert!((s.stance.across - 0.3).abs() < 0.01, "{:?}", s.stance);
        assert!(
            (s.stance.forward - FORWARD_RANGE.1).abs() < 0.01,
            "kept in range"
        );
        while s.phase != Phase::Ball || s.played.is_some() {
            now += 0.02;
            s.tick_on(now);
        }
        assert!(
            (s.stance.across - 0.3).abs() < 0.01,
            "not put back each ball"
        );
    }

    #[test]
    fn copying_the_poses_again_costs_no_ball() {
        let (mut s, now) = on_camera(Players::One);
        let before = s.before.clone();
        s.input(Input::Repose, now + 0.5);
        assert_eq!(s.phase, Phase::Poses);
        s.input(Input::Posed, now + 9.0);
        assert_eq!(
            (s.before.balls, s.before.log.len()),
            (before.balls, before.log.len())
        );
        s.input(Input::Back, now + 9.5);
        s.open(now + 10.0);
        assert_eq!(s.phase, Phase::Ball, "measured already");
    }

    #[test]
    fn a_second_player_copies_the_poses_too() {
        let (mut s, mut now) = on_camera(Players::Two);
        while s.phase != Phase::Break {
            now += 0.05;
            s.tick_on(now);
        }
        s.open(now);
        assert_eq!(s.phase, Phase::Poses);
    }

    #[test]
    fn only_a_phone_batter_practises_and_may_stop_at_once() {
        let mut s = Session::new(5);
        s.open(0.0);
        assert_eq!(s.phase, Phase::Ball);
        let mut s = Session::new(5);
        s.input(Input::Batting(Batting::Phone), 0.0);
        s.input(Input::Lag(Some(0.0)), 0.0);
        s.open(0.0);
        s.input(Input::Go, 1.0);
        assert_eq!(s.phase, Phase::Ball);
    }

    #[test]
    fn a_ball_left_that_bowls_a_phone_batter_is_heard_to_hit_the_stumps() {
        let mut bowled = 0;
        for seed in 0..200 {
            let mut s = Session::new(seed);
            s.input(Input::Batting(Batting::Phone), 0.0);
            s.input(Input::Lag(Some(0.0)), 0.0);
            s.open(0.0);
            s.open(0.0);
            let mut now = s.release;
            let mut heard = Vec::new();
            while s.played.is_none() {
                now += 1.0 / 60.0;
                heard.extend(s.tick(now));
            }
            if s.played.as_ref().is_some_and(|p| p.stumps.is_some()) {
                bowled += 1;
                for _ in 0..60 {
                    now += 1.0 / 60.0;
                    heard.extend(s.tick(now));
                }
                let stumps = heard.iter().filter(|s| **s == Sound::Stumps).count();
                assert_eq!(stumps, 1, "seed {seed}");
            }
        }
        assert!(bowled > 0, "some ball hits the stumps");
    }

    #[test]
    fn the_bat_follows_the_pull_and_is_swung_from_there() {
        let mut s = Session::new(5);
        s.open(0.0);
        let mut now = s.release - 0.5;
        s.tick(now);
        s.pull(Some(0.5));
        let mut last = s.backlift.at(s.ball_time(now));
        for _ in 0..30 {
            now += 1.0 / 60.0;
            s.tick(now);
            let lift = s.backlift.at(s.ball_time(now));
            assert!((lift - last).abs() < 0.15, "no jump: {last} to {lift}");
            last = lift;
        }
        assert_eq!(s.backlift, Backlift::Held(0.5));
        let shot = Input::Shot {
            key: Key::Any,
            soft: false,
        };
        s.input(shot, s.release - 0.4);
        assert!(
            s.shot.is_none(),
            "let go too soon, and the ball is still on"
        );
        s.input(shot, now.max(s.release));
        assert!(s.shot.is_some());
        s.pull(Some(0.0));
        s.tick(now + 0.2);
        assert_eq!(
            s.backlift,
            Backlift::Held(0.5),
            "the shot keeps its backlift"
        );
    }

    #[test]
    fn the_caption_teaches_the_pull_until_one_is_timed() {
        let shot = Input::Shot {
            key: Key::Any,
            soft: false,
        };
        let begin = || {
            let mut s = Session::new(5);
            s.input(Input::Batting(Batting::Pull), 0.0);
            s.open(0.0);
            s
        };
        let mut s = begin();
        s.pull(Some(0.0));
        assert_eq!(
            s.caption(0.0).as_deref(),
            Some("Hold the mouse button and drag down")
        );
        s.touch = true;
        assert_eq!(s.caption(0.0).as_deref(), Some("Hold and drag down"));
        s.touch = false;
        s.pull(Some(1.0));
        assert_eq!(s.caption(0.0).as_deref(), Some("Let go on the green"));
        s.input(shot, 0.0);
        s.pull(Some(0.0));
        assert_eq!(
            s.caption(0.0).as_deref(),
            Some("Hold the mouse button and drag down"),
            "let go in the run-up: again"
        );

        let (ideal, _) = shot::ideal(&s.delivery.flight, &s.stance).unwrap();
        for (off, learned) in [(0.0, true), (-0.5, false)] {
            let mut s = begin();
            s.pull(Some(1.0));
            let now = s.release + f64::from(ideal + off);
            s.input(shot, now);
            assert!(s.shot.is_some());
            s.next_ball(now);
            let bowler = s.delivery.style.name;
            assert_eq!(s.caption(now).as_deref() == Some(bowler), learned, "{off}");
        }
    }

    #[test]
    fn the_caption_teaches_the_push_until_one_is_timed_by_hand() {
        for (by_hand, off, learned) in [(true, 0.0, true), (true, -0.5, false), (false, 0.0, false)]
        {
            let mut s = Session::new(5);
            let bowler = s.delivery.style.name;
            s.input(Input::Batting(Batting::Push), 0.0);
            s.open(0.0);
            assert_eq!(
                s.caption(0.0).as_deref(),
                Some("Flick the mouse up on the green")
            );
            s.touch = true;
            assert_eq!(s.caption(0.0).as_deref(), Some("Flick up on the green"));

            s.by_hand = by_hand;
            if !by_hand {
                assert_eq!(s.caption(0.0).as_deref(), Some(bowler), "on the keys");
            }
            let (ideal, _) = shot::ideal(&s.delivery.flight, &s.stance).unwrap();
            let now = s.release + f64::from(ideal + off);
            let key = Key::Any;
            s.input(Input::Shot { key, soft: false }, now);
            assert!(s.shot.is_some());
            s.next_ball(now);
            s.by_hand = true;
            assert_eq!(s.coaching().is_none(), learned, "{by_hand} {off}");
        }
    }

    #[test]
    fn the_batter_takes_the_bat_back_without_a_jump() {
        let mut s = Session::new(5);
        s.open(0.0);
        let mut now = s.release - 0.2;
        s.pull(Some(0.0));
        for _ in 0..10 {
            now += 1.0 / 60.0;
            s.tick(now);
        }
        assert_eq!(s.backlift, Backlift::Held(0.0));
        s.pull(None);
        s.tick(now + 0.01);
        assert!(matches!(s.backlift, Backlift::Held(l) if l < 0.2));
        s.tick(now + 0.1);
        s.tick(now + 0.2);
        assert_eq!(s.backlift, Backlift::Timed);
    }

    #[test]
    fn the_rival_in_the_menu_is_the_one_you_play() {
        for seed in 0..20 {
            let mut s = Session::new(seed);
            s.input(Input::Nation(Nation::WestIndies), 0.0);
            let shown = s.sides;
            s.open(0.0);
            assert_eq!(s.sides, shown, "seed {seed}");
        }
    }

    /// Plays every ball of the innings left alone, and its replays.
    fn leave_the_innings(s: &mut Session, now: &mut f64) {
        while !matches!(s.phase, Phase::Break | Phase::Over) {
            *now += 1.0 / 30.0;
            s.tick_on(*now);
            assert!(*now < 2000.0, "the innings ends");
        }
    }

    #[test]
    fn player_two_chases_what_player_one_set_with_the_same_limits() {
        let mut s = Session::new(7);
        s.input(Input::Players(Players::Two), 0.0);
        s.input(Input::Nation(Nation::India), 0.0);
        s.input(Input::Rival(Nation::England), 0.0);
        s.openers[1][0].hand = Hand::Left;
        s.input(Input::Difficulty(Difficulty::Hard), 0.0);
        s.open(0.0);
        assert_eq!(s.innings.target, None, "Player 1 sets the target");
        assert_eq!(s.sides.batting, Nation::India);
        let mut now = 0.0;
        leave_the_innings(&mut s, &mut now);
        assert_eq!(s.phase, Phase::Break);
        let made = s.done[0].runs;
        assert_eq!(made, 0, "every ball left alone");
        s.done[0].runs = 12;
        let first = s.done[0].clone();
        s.open(now);
        assert_eq!(s.phase, Phase::Ball);
        assert_eq!(s.innings.target, Some(first.runs + 1));
        assert_eq!(s.innings.format, first.format);
        assert_eq!(s.innings.difficulty, Difficulty::Hard);
        assert_eq!(s.innings.hand(), Hand::Left);
        assert_eq!(s.stance.hand, Hand::Left);
        assert_eq!(s.sides.batting, Nation::England);
        assert_eq!(s.sides.fielding, Nation::India);
        leave_the_innings(&mut s, &mut now);
        assert_eq!(s.phase, Phase::Over);
        assert_eq!(s.result(), "India win! Player 1 won by 12 runs");
        s.input(Input::Back, now);
        assert_eq!(s.phase, Phase::Menu);
        // Starting from the menu puts Player 1 back on strike.
        s.input(Input::Go, now);
        assert_eq!(s.sides.batting, Nation::India);
        assert_eq!(s.innings.target, None);
    }

    #[test]
    fn two_players_never_bat_for_the_same_side() {
        let mut s = Session::new(1);
        s.input(Input::Players(Players::Two), 0.0);
        let Sides { batting, fielding } = s.sides;
        assert_ne!(batting, fielding);
        s.input(Input::Rival(batting), 0.0);
        assert_eq!(
            s.sides.fielding, fielding,
            "Player 2 can't take Player 1's side"
        );
        s.input(Input::Nation(fielding), 0.0);
        assert_eq!(s.sides.batting, fielding, "picking the other's side swaps");
        assert_eq!(s.sides.fielding, batting);
    }

    #[test]
    fn pressing_as_the_hint_crosses_the_middle_meets_the_ball() {
        for seed in 0..12 {
            let mut s = Session::new(seed);
            s.difficulty = Difficulty::Easy;
            s.open(0.0);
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

    /// A game with the player bowling, as `choices` have it, at its first ball.
    fn spell(seed: u64, choices: &[Input]) -> Session {
        let mut s = Session::new(seed);
        s.input(Input::Play(Play::Bowl), 0.0);
        for &i in choices {
            s.input(i, 0.0);
        }
        s.open(0.0);
        s
    }

    /// Runs in from `now` and lets go `late`, or never, then plays on until the
    /// next ball or the end. Returns the ball, and when it was over.
    fn bowl(s: &mut Session, mut now: f64, late: Option<f32>) -> (Played, f64) {
        assert!(s.at_the_mark());
        s.input(Input::Bowl, now);
        let mut pressed = late.is_none();
        let mut played = None;
        while !s.at_the_mark() && s.phase != Phase::Over {
            now += 1.0 / 60.0;
            s.tick(now);
            let at = s.release + f64::from(late.unwrap_or(0.0) - GREEN);
            if !pressed && now >= at {
                s.input(Input::Bowl, at);
                pressed = true;
            }
            if matches!(s.phase, Phase::Replay { .. }) {
                s.input(Input::Go, now);
            }
            played = s.played.clone().or(played);
            s.past_the_cards(now);
        }
        (played.expect("it was bowled"), now)
    }

    #[test]
    fn a_player_bowls_a_whole_game_and_defends_or_loses_it() {
        let mut ends = [0; 2];
        for seed in 0..12 {
            let mut s = spell(seed, &[Input::Bowler(seed as usize % 5)]);
            let ours = s.teams[0];
            assert_eq!(s.sides.fielding, ours);
            let mut now = 1.0;
            let mut n = 0;
            while s.phase != Phase::Over {
                s.input(Input::Grip(n % 3), now);
                s.input(Input::Nudge([1, -1, -1, 1][n % 4], 0), now);
                (_, now) = bowl(&mut s, now, Some(0.0));
                n += 1;
            }
            let won = s.result().starts_with(ours.name());
            assert_eq!(won, s.innings.status() == Status::Lost, "{}", s.result());
            ends[usize::from(won)] += 1;
            s.input(Input::Back, now);
            assert_eq!(s.phase, Phase::Menu);
            assert_eq!(s.teams[0], ours);
        }
        assert!(ends[0] > 0 && ends[1] > 0, "{ends:?}");
    }

    #[test]
    fn the_bowler_waits_to_be_told_and_the_arrows_move_the_spot_as_it_is_seen() {
        let mut s = spell(3, &[]);
        for i in 0..600 {
            s.tick(f64::from(i) / 60.0);
        }
        assert!(s.at_the_mark());
        let was = s.spell.spot;
        // The left arrow, to the left as the bowler looks: -x.
        s.input(Input::Nudge(1, 0), 10.0);
        assert!(s.spell.spot.x < was.x);
        s.input(Input::Nudge(0, 1), 10.0);
        assert!(s.spell.spot.y < was.y, "up is nearer the batter");
        for _ in 0..100 {
            s.input(Input::Nudge(-1, -1), 10.0);
        }
        assert!(s.spell.spot.x <= 0.8 && s.spell.spot.y <= 11.0);
        let spot = s.spell.spot;
        bowl(&mut s, 10.0, Some(0.0));
        assert_eq!(s.spell.spot, spot, "kept for the next ball");
    }

    #[test]
    fn a_press_as_the_bowler_sets_off_does_not_let_go_and_none_at_all_is_a_no_ball() {
        let mut s = spell(3, &[]);
        s.input(Input::Bowl, 1.0);
        s.input(Input::Bowl, 1.1);
        assert!(s.played.is_none());
        let mut s = spell(3, &[]);
        let (p, _) = bowl(&mut s, 1.0, None);
        assert_eq!(p.extra, Some(Extra::NoBall));
        assert_eq!(s.innings.balls, 0);
        assert!(s.innings.runs >= 1);
    }

    /// Quits `s` at `now` and goes back, once by the menu and once by way of
    /// what the browser keeps.
    fn quit_and_resume(s: &Session, now: f64) -> [Session; 2] {
        let mut here = s.clone();
        here.input(Input::Back, now);
        assert_eq!(here.phase, Phase::Menu);
        let line = here.kept.as_ref().expect("it is kept").write();
        let mut later = Session::new(77);
        later.kept = Match::read(&line);
        assert_eq!(later.kept.as_ref().expect("it reads").write(), line);
        // The menu's choices are for a new match.
        for s in [&mut here, &mut later] {
            for i in [
                Input::Overs(10),
                Input::Play(Play::Bat),
                Input::Players(Players::Two),
                Input::Side(Build::Woman),
                Input::Difficulty(Difficulty::Hard),
                Input::Bowler(2),
            ] {
                s.input(i, now);
            }
            s.input(Input::Go, now);
            assert!(s.kept.is_none());
        }
        [here, later]
    }

    fn told(i: &Innings) -> String {
        game::book::write(i)
    }

    #[test]
    fn a_match_quit_at_any_moment_goes_on_from_there() {
        let mut seen = std::collections::BTreeSet::new();
        for (seed, players, play) in [
            (1, Players::One, Play::Bat),
            (2, Players::One, Play::Bowl),
            (3, Players::One, Play::Both),
            (4, Players::Two, Play::Bat),
            (5, Players::Two, Play::Both),
        ] {
            let mut ticks = 0;
            whole_match(seed, players, play, seed % 2 == 1, |s| {
                ticks += 1;
                let now = s.ticked;
                if ticks % 41 != 0 && s.phase != Phase::Break {
                    return;
                }
                let Some(kept) = s.standing(now) else {
                    assert!(s.phase == Phase::Over || s.turn == 0);
                    return;
                };
                // A ball not let go is not in the book, and one that was is.
                let more = kept.innings.log.len() - s.before.log.len();
                if s.phase == Phase::Ball {
                    let away = s.ball_time(now) > 0.0
                        || matches!(s.spell.stage, Stage::LetGo(_)) && s.bowling();
                    assert_eq!(more, usize::from(away), "{:?}", s.ball_time(now));
                    seen.insert(if away { "after" } else { "before" });
                }
                for back in quit_and_resume(s, now) {
                    assert_eq!(back.turns, s.turns);
                    assert_eq!((back.turn, back.teams), (s.turn, s.teams));
                    assert_eq!((back.players, back.play), (players, play));
                    assert_eq!((back.format, back.build), (s.format, s.build));
                    assert_eq!(back.difficulty, s.difficulty);
                    assert_eq!(told(&back.innings), told(&kept.innings));
                    if s.phase == Phase::Break {
                        assert_eq!(back.phase, Phase::Break);
                        assert_eq!(back.done.len(), s.done.len());
                        seen.insert("break");
                    }
                    match &back.phase {
                        Phase::Ball => {
                            assert_eq!(back.innings.status(), Status::Batting);
                            assert_eq!(back.stance.hand, back.innings.hand());
                            if back.bowling() {
                                assert!(back.at_the_mark() || back.choosing());
                                assert_eq!(back.spell.style().name, back.innings.style().name);
                            }
                        }
                        Phase::NextBatter { .. } => _ = seen.insert("wicket"),
                        Phase::Openers { .. } => _ = seen.insert("openers"),
                        Phase::Break => {}
                        Phase::Over => assert_ne!(back.innings.status(), Status::Batting),
                        other => panic!("{other:?}"),
                    }
                }
            });
        }
        for what in ["before", "after", "wicket", "break", "openers"] {
            assert!(seen.contains(what), "{what}: {seen:?}");
        }
    }

    /// Ends the innings of `s` at `now` with `runs` made.
    fn end_with(s: &mut Session, runs: u16, now: f64) {
        s.innings.runs = runs;
        s.innings.balls = s.innings.format.balls();
        s.next_ball(now);
        assert_eq!(s.phase, Phase::Over);
    }

    /// Goes on from a result, by way of the knockout if it is shown.
    fn play_on(s: &mut Session, now: f64) {
        if s.cup_to_show() {
            s.input(Input::Again, now);
            assert!(s.at_the_cup);
        }
        s.input(Input::Again, now);
        assert_ne!(s.phase, Phase::Over);
    }

    #[test]
    fn a_batter_who_wins_goes_on_until_champions_to_the_same_chase() {
        let mut s = Session::new(3);
        s.input(Input::Nation(Nation::India), 0.0);
        s.input(Input::Difficulty(Difficulty::Medium), 0.0);
        s.open(0.0);
        let target = s.innings.target.expect("a chase");
        let mut now = 10.0;
        let mut met = vec![s.teams[1]];
        for round in 1..ROUNDS {
            assert!(!s.innings.keen);
            end_with(&mut s, target + 3, now);
            let cup = s.cup.expect("a knockout");
            assert_eq!((cup.round, cup.going()), (round, true));
            s.input(Input::Go, now + 0.1);
            assert_eq!(s.phase, Phase::Over, "a press meant for the ball");
            s.input(Input::Go, now + 2.0);
            assert!(s.at_the_cup && s.phase == Phase::Over, "the knockout");
            s.input(Input::Go, now + 2.1);
            assert_eq!(s.phase, Phase::Over, "a press too many");
            s.input(Input::Go, now + 3.0);
            assert_eq!(s.phase, Phase::Ball);
            assert_eq!((s.innings.target, s.innings.runs), (Some(target), 0));
            assert_eq!(s.teams, [Nation::India, cup.opponent()]);
            assert_eq!(s.sides.fielding, cup.opponent());
            assert!(!met.contains(&s.teams[1]), "never one knocked out");
            met.push(s.teams[1]);
            now += 10.0;
        }
        assert!(s.innings.keen, "the final");
        end_with(&mut s, target, now);
        assert!(s.cup.expect("a knockout").champions());
        assert!(s.standing(now).is_none(), "nothing is left to play");
        play_on(&mut s, now);
        assert_eq!(s.cup.map(|c| (c.round, c.out)), Some((0, false)));
        assert_eq!(
            (s.teams[0], s.innings.target),
            (Nation::India, Some(target))
        );
        assert!(!s.innings.keen);
        assert_eq!(s.difficulty, Difficulty::Medium);
    }

    #[test]
    fn a_side_knocked_out_starts_the_same_draw_again() {
        let mut s = Session::new(5);
        s.open(0.0);
        let (teams, target) = (s.teams, s.innings.target.expect("a chase"));
        end_with(&mut s, target, 10.0);
        play_on(&mut s, 10.0);
        assert_ne!(s.teams, teams);
        end_with(&mut s, target - 1, 20.0);
        assert!(s.cup.expect("a knockout").out);
        assert!(s.standing(20.0).is_none());
        play_on(&mut s, 20.0);
        assert_eq!((s.phase.clone(), s.teams), (Phase::Ball, teams));
        assert_eq!(s.innings.target, Some(target));
        assert_eq!(s.cup.map(|c| c.round), Some(0));
        // Out at the first, there is nothing to show: again at one press.
        end_with(&mut s, target - 1, 30.0);
        assert!(!s.cup_to_show());
        s.input(Input::Again, 30.0);
        assert_eq!((s.phase.clone(), s.teams), (Phase::Ball, teams));
    }

    #[test]
    fn the_next_round_waits_for_a_player_who_leaves() {
        for play in [Play::Bat, Play::Bowl, Play::Both] {
            let (mut s, now) = (1..40)
                .map(|seed| whole_match(seed, Players::One, play, true, |_| {}))
                .find(|(s, _)| s.cup.expect("a knockout").round == 1)
                .expect("one is won");
            // As if it were the semi-final.
            let cup = s.cup.as_mut().expect("a knockout");
            cup.round = 2;
            let next = *cup;
            for _ in 0..2 {
                // From the result, and then before a ball of it is bowled.
                for back in &mut quit_and_resume(&s, now) {
                    assert_eq!(back.cup, Some(next), "{play:?}");
                    assert_eq!(back.teams[1], next.opponent());
                    assert!(back.done.is_empty());
                    assert_eq!(matches!(back.phase, Phase::Toss { .. }), play == Play::Both);
                    back.past_the_cards(now);
                    assert_eq!(back.phase, Phase::Ball);
                    assert_eq!((back.innings.runs, back.innings.balls), (0, 0));
                    assert!(back.innings.keen, "the final");
                }
                if s.phase == Phase::Over {
                    play_on(&mut s, now);
                }
            }
        }
    }

    #[test]
    fn a_tie_is_played_again_and_two_players_have_no_knockout() {
        let mut s = Session::new(1);
        s.input(Input::Play(Play::Both), 0.0);
        s.open(0.0);
        let teams = s.teams;
        end_with_tie(&mut s, 10.0);
        assert_eq!(s.cup.map(|c| (c.round, c.going())), Some((0, true)));
        s.input(Input::Again, 10.0);
        assert!(matches!(s.phase, Phase::Toss { .. }));
        assert_eq!(s.teams, teams);
        s.input(Input::Back, 20.0);
        s.input(Input::New, 20.0);
        s.input(Input::Back, 20.0);
        s.input(Input::Players(Players::Two), 20.0);
        assert_eq!(s.cup, None);
    }

    /// Has both sides of `s` make as many.
    fn end_with_tie(s: &mut Session, now: f64) {
        s.innings.runs = 9;
        s.done = vec![s.innings.clone()];
        s.take_sides(1);
        s.innings = s.innings.clone();
        s.innings.target = Some(10);
        end_with(s, 9, now);
        assert!(s.result().starts_with("A tie!"), "{}", s.result());
    }

    #[test]
    fn a_new_match_drops_the_kept_one() {
        let mut s = spell(5, &[]);
        let (_, now) = bowl(&mut s, 1.0, Some(0.0));
        s.input(Input::Back, now);
        let was = s.kept.clone().expect("kept").write();
        // It is there to go back to until the new one starts.
        s.input(Input::New, now);
        assert!(s.anew && s.phase == Phase::Menu);
        s.input(Input::Back, now);
        assert!(!s.anew);
        assert_eq!(s.kept.as_ref().expect("still kept").write(), was);
        s.input(Input::New, now);
        s.input(Input::Overs(5), now);
        s.input(Input::Go, now);
        assert!(s.kept.is_none() && s.phase != Phase::Menu);
        assert_eq!(s.format.overs, 5);
        s.past_the_cards(now);
        let (_, now) = bowl(&mut s, now, Some(0.0));
        s.input(Input::Back, now);
        assert_ne!(s.kept.as_ref().expect("the new one").write(), was);
    }

    #[test]
    fn a_kept_match_that_has_been_spoilt_is_dropped_whole() {
        let mut s = spell(5, &[]);
        let (_, now) = bowl(&mut s, 1.0, Some(0.0));
        let line = s.standing(now).expect("it stands").write();
        assert!(Match::read(&line).is_some());
        for (was, is) in [
            ("v=1", "v=2"),
            ("overs=2", "overs=3"),
            ("turn=0", "turn=1"),
            ("play=bowl", "play=bat"),
            ("nation=", "nation=x"),
            ("seed=", "seed=-"),
            (" innings=", " inning="),
            ("innings=", "innings=;"),
        ] {
            assert!(line.contains(was), "{was} in {line}");
            assert!(Match::read(&line.replace(was, is)).is_none(), "{is}");
        }
        assert!(Match::read("").is_none());
        for n in 0..line.len() - 1 {
            if let Some(cut) = line.get(..n) {
                // It is refused, or still a match that can be gone on with.
                if let Some(kept) = Match::read(cut) {
                    let mut s = Session::new(1);
                    s.kept = Some(kept);
                    s.input(Input::Go, 0.0);
                    assert_ne!(s.phase, Phase::Menu);
                }
            }
        }
    }

    /// How many of the fielders of `s` are where its grip wants one.
    fn in_place(s: &Session) -> usize {
        let wants = s.innings.field_for(s.spell.grip(), s.spell.action);
        let there = |f: &&Fielder| wants.iter().any(|w| w.at == f.at);
        s.delivery.field.iter().filter(there).count()
    }

    #[test]
    fn the_field_jogs_across_for_a_new_grip_if_there_is_time() {
        let mut s = spell(5, &[]);
        assert_eq!(in_place(&s), 11);
        s.input(Input::Grip(2), 1.0);
        assert!(in_place(&s) < 8, "no one is there at once");
        let mut hurried = s.clone();
        let mut now = 1.0;
        let mut was = s.delivery.field;
        while now < 20.0 {
            now += 1.0 / 60.0;
            s.tick(now);
            for (f, w) in s.delivery.field.iter().zip(&was) {
                assert!(f.at.distance(w.at) < 0.12, "{} jumps", f.name);
            }
            was = s.delivery.field;
        }
        assert_eq!(in_place(&s), 11, "with time they all are");
        // Bowled at once, they all stop part of the way, and that is the field.
        let first = hurried.delivery.field;
        hurried.input(Input::Bowl, 1.0);
        let green = hurried.release - f64::from(GREEN);
        // It is too late for another grip to move anyone.
        let mut changed = hurried.clone();
        changed.input(Input::Grip(0), 1.1);
        let mut now = 1.0;
        while now < green {
            now += 1.0 / 60.0;
            hurried.tick(now);
            changed.tick(now);
            assert_eq!(changed.delivery.field, hurried.delivery.field);
        }
        let seen = hurried.delivery.field;
        assert!(in_place(&hurried) < 11);
        let moved = |(f, w): (&Fielder, &Fielder)| f.at.distance(w.at) > 2.0;
        assert!(seen.iter().zip(&first).any(moved));
        assert!(seen.iter().all(|f| f.going == Vec2::ZERO));
        hurried.input(Input::Bowl, green);
        let played = hurried.played.as_ref().expect("bowled").delivery.field;
        assert_eq!(played.map(|f| f.at), seen.map(|f| f.at));
    }

    #[test]
    fn the_bowler_changes_before_an_over_and_only_the_side_within_one() {
        let mut s = spell(5, &[Input::Bowler(4)]);
        assert_eq!(s.delivery.style.name, "Leg-spinner");
        s.input(Input::Bowler(1), 1.0);
        assert_eq!(s.delivery.style.name, "Leg-spinner", "not from the mark");
        s.input(Input::Rebowl, 1.0);
        assert!(s.choosing());
        s.input(Input::Bowler(1), 1.0);
        s.input(Input::Arm(Hand::Left), 1.0);
        assert_eq!(s.delivery.style.name, "Swing bowler");
        assert_eq!(s.delivery.action.arm, Hand::Left);
        s.input(Input::Go, 1.0);
        let (p, mut now) = bowl(&mut s, 1.0, None);
        assert_eq!(p.delivery.action.arm, Hand::Left);
        // One has been bowled, though it does not count.
        s.input(Input::Rebowl, now);
        assert!(!s.choosing() && !s.may_rebowl());
        s.input(Input::Bowler(0), now);
        s.input(Input::Arm(Hand::Right), now);
        s.input(Input::Around(true), now);
        assert_eq!(s.delivery.style.name, "Swing bowler");
        assert_eq!(s.delivery.action.arm, Hand::Left);
        assert!(s.delivery.action.around);
        while s.innings.balls < 6 && s.phase != Phase::Over {
            (_, now) = bowl(&mut s, now, Some(0.0));
            s.innings.wickets = 0;
            s.innings.runs = 0;
        }
        s.input(Input::Rebowl, now);
        s.input(Input::Bowler(3), now);
        assert_eq!(s.delivery.style.name, "Off-spinner");
    }

    #[test]
    fn who_bowls_is_chosen_first_and_on_its_own() {
        let mut s = Session::new(5);
        s.input(Input::Play(Play::Bowl), 0.0);
        s.input(Input::Go, 0.0);
        assert!(s.choosing());
        // The press that got here goes no further.
        s.input(Input::Go, 0.1);
        assert!(s.choosing());
        // Nothing of how it is bowled is asked yet.
        let was = s.clone();
        for i in [
            Input::Grip(1),
            Input::Nudge(1, 1),
            Input::Aim(Vec2::new(0.3, 2.0)),
            Input::Around(true),
        ] {
            s.input(i, 1.0);
        }
        assert_eq!((s.spell.held(), s.spell.spot), (0, was.spell.spot));
        assert!(!s.spell.action.around && s.played.is_none());
        s.input(Input::Bowler(4), 1.0);
        s.input(Input::Arm(Hand::Left), 1.0);
        s.tick(60.0);
        assert!(s.choosing(), "it waits as long as it takes");
        s.input(Input::Go, 60.0);
        assert!(s.at_the_mark());
        assert_eq!(s.delivery.style.name, "Leg-spinner");
        assert_eq!(s.delivery.action.arm, Hand::Left);
    }

    #[test]
    fn a_spot_is_aimed_at_where_it_is_picked_until_the_bowler_comes_in() {
        let mut s = spell(3, &[]);
        let spot = Vec2::new(0.25, 7.4);
        s.input(Input::Aim(spot), 1.0);
        assert_eq!(s.spell.spot, spot);
        assert_eq!(s.zoomed(s.ball_time(1.0)), 1.0);
        // Off to the side is the nearest it may be.
        s.input(Input::Aim(Vec2::new(-2.0, -1.0)), 1.0);
        assert_eq!(s.spell.spot, Vec2::new(-0.8, 0.6));
        s.input(Input::Aim(spot), 1.0);
        s.input(Input::Bowl, 1.0);
        s.input(Input::Aim(Vec2::ZERO), 1.1);
        assert_eq!(s.spell.spot, spot);
        // The view is back with the bowler before they set off.
        assert!(s.zoomed(s.ball_time(1.02)) > 0.95);
        let (_, run) = run_up(s.delivery.bowler);
        assert_eq!(s.zoomed(-run), 0.0);
    }

    #[test]
    fn a_bowler_told_to_come_in_while_changing_sides_gets_across_first() {
        for still in [false, true] {
            let mut s = spell(3, &[]);
            s.still = still;
            s.tick(1.0);
            s.input(Input::Around(true), 1.0);
            s.tick(1.05);
            s.input(Input::Bowl, 1.05);
            assert!(s.spell.crossing());
            let (_, run) = run_up(s.delivery.bowler);
            let mut now = 1.05;
            while s.ball_time(now) < -run {
                now += 1.0 / 60.0;
                s.tick(now);
            }
            assert!(!s.spell.crossing() && s.zoomed(s.ball_time(now)) == 0.0);
            assert_eq!(s.spell.stage, Stage::RunUp);
        }
    }

    /// Plays a whole match, batting by leaving or hitting every ball and
    /// bowling on the green, `see`ing each tick.
    fn whole_match(
        seed: u64,
        players: Players,
        play: Play,
        well: bool,
        mut see: impl FnMut(&Session),
    ) -> (Session, f64) {
        let mut s = Session::new(seed);
        s.input(Input::Players(players), 0.0);
        s.input(Input::Play(play), 0.0);
        s.open(0.0);
        let now = play_out(&mut s, 0.0, well, &mut see);
        (s, now)
    }

    /// Plays a match on from `now` to its result.
    fn play_out(s: &mut Session, mut now: f64, well: bool, mut see: impl FnMut(&Session)) -> f64 {
        while s.phase != Phase::Over {
            now += 1.0 / 20.0;
            s.tick_on(now);
            see(s);
            if matches!(s.phase, Phase::Replay { .. } | Phase::Break) {
                s.input(Input::Go, now);
            } else if s.bowling() && s.phase == Phase::Ball {
                let green = s.release - f64::from(GREEN);
                match s.spell.stage {
                    Stage::Mark => s.input(Input::Bowl, now),
                    Stage::RunUp if now >= green => s.input(Input::Bowl, green),
                    _ => {}
                }
            } else if well
                && s.played.is_none()
                && let Some((at, _)) = shot::ideal(&s.delivery.flight, &s.stance)
                && s.ball_time(now) >= at
            {
                let key = Key::Any;
                s.input(Input::Shot { key, soft: false }, s.release + f64::from(at));
            }
            assert!(now < 12000.0, "it ends");
        }
        now
    }

    #[test]
    fn every_kind_of_match_is_played_to_a_result() {
        for (players, play, most) in [
            (Players::One, Play::Bat, 1),
            (Players::One, Play::Bowl, 1),
            (Players::One, Play::Both, 2),
            (Players::Two, Play::Bat, 2),
            (Players::Two, Play::Bowl, 2),
            (Players::Two, Play::Both, 4),
        ] {
            for (seed, well) in [(1, true), (2, false), (3, true)] {
                let mut out_of_step = 0;
                let (mut s, mut now) = whole_match(seed, players, play, well, |s| {
                    if s.phase == Phase::Ball {
                        let [(_, facing), _] = s.in_now();
                        out_of_step += usize::from(facing.hand != s.stance.hand);
                    }
                });
                let what = format!("{players:?} {play:?} {seed}: {}", s.result());
                assert_eq!(out_of_step, 0, "{what}");
                assert_eq!(s.innings_to_play(), most, "{what}");
                assert!(s.result().contains(['w', 's']), "{what}");
                if most > 1 {
                    let [a, b] = [Team::First, Team::Second].map(|t| s.total(t));
                    let ahead = match a.cmp(&b) {
                        std::cmp::Ordering::Greater => Some(Team::First),
                        std::cmp::Ordering::Less => Some(Team::Second),
                        std::cmp::Ordering::Equal => None,
                    };
                    assert_eq!(s.won().expect("a result").team(), ahead, "{what}");
                    assert!(s.done.len() == most || s.done.len() == most - 1);
                }
                let teams = s.teams;
                // On at a press: another from its start.
                if seed == 1 {
                    let next = s.due().map_or(teams, |m| m.teams);
                    play_on(&mut s, now);
                    let toss = matches!(s.phase, Phase::Toss { .. });
                    assert_eq!(toss, play == Play::Both, "{what}");
                    assert!(s.done.is_empty() && s.turn == 0, "{what}");
                    assert_eq!(s.turns, fixture::turns(players, play, Team::First));
                    assert_eq!((s.teams, s.play, s.players), (next, play, players));
                    s.past_the_cards(now);
                    assert_eq!((s.innings.runs, s.innings.balls), (0, 0), "{what}");
                    assert_eq!(s.innings.target.is_some(), most == 1, "{what}");
                    now = play_out(&mut s, now, well, |_| {});
                    assert_eq!((s.teams, s.innings_to_play()), (next, most));
                    assert!(s.result().contains(['w', 's']), "{what}");
                }
                // The menu is as it was, for another.
                s.input(Input::Back, now);
                assert_eq!(s.phase, Phase::Menu);
                assert_eq!((s.teams[0], s.play, s.players), (teams[0], play, players));
                assert!(s.done.is_empty());
            }
        }
    }

    #[test]
    fn the_winner_of_the_toss_chooses_and_a_computer_says_what_it_chose() {
        let toss = |seed, players| {
            let mut s = Session::new(seed);
            s.input(Input::Players(players), 0.0);
            s.input(Input::Play(Play::Both), 0.0);
            s.input(Input::Go, 0.0);
            s
        };
        let mut computer = [0; 2];
        for seed in 0..40 {
            for players in [Players::One, Players::Two] {
                for bat in [true, false] {
                    let mut s = toss(seed, players);
                    let Phase::Toss { won, .. } = s.phase else {
                        panic!("no toss")
                    };
                    let theirs = s.computer_bats();
                    assert_eq!(
                        theirs.is_some(),
                        players == Players::One && won == Team::Second
                    );
                    s.input(Input::BatFirst(bat), 0.0);
                    let bats = match theirs {
                        Some(bats) => {
                            assert!(matches!(s.phase, Phase::Toss { .. }), "not theirs to say");
                            s.input(Input::Go, 1.0);
                            computer[usize::from(bats)] += 1;
                            bats
                        }
                        None => bat,
                    };
                    assert_eq!(s.turn().side, if bats { won } else { won.other() });
                    assert_eq!(s.innings.target, None);
                }
            }
        }
        assert!(computer.iter().all(|&n| n > 4), "{computer:?}");
    }

    #[test]
    fn the_openers_are_chosen_go_out_together_and_are_remembered() {
        let mut s = Session::new(3);
        s.input(Input::Go, 0.0);
        assert!(matches!(s.phase, Phase::Openers { .. }));
        s.input(Input::Hand(0, Hand::Left), 0.1);
        s.input(Input::Side(Build::Woman), 0.1);
        s.input(Input::Hand(1, Hand::Right), 0.1);
        // Only the two who open.
        s.input(Input::Hand(2, Hand::Left), 0.1);
        s.input(Input::Go, 0.2);
        assert!(matches!(s.phase, Phase::Openers { .. }), "too soon");
        s.input(Input::Go, 1.0);
        assert_eq!(s.phase, Phase::Ball);
        let [(a, facing), (b, other)] = s.in_now();
        assert_eq!((a, b), (0, 1));
        assert_eq!((facing.hand, facing.build), (Hand::Left, Build::Man));
        assert_eq!((other.hand, s.stance.hand), (Hand::Right, Hand::Left));
        assert_eq!(s.innings.guard(2).hand, Hand::Right);
        s.input(Input::Back, 2.0);
        s.open(3.0);
        assert_eq!(s.stance.hand, Hand::Left);
    }

    #[test]
    fn everyone_in_a_match_is_built_as_the_menu_says() {
        for build in [Build::Man, Build::Woman] {
            for players in [Players::One, Players::Two] {
                let mut s = Session::new(9);
                s.input(Input::Players(players), 0.0);
                s.input(Input::Play(Play::Both), 0.0);
                s.input(Input::Side(build), 0.0);
                s.open(0.0);
                for turn in 0..s.turns.len() {
                    s.begin(turn, 1.0);
                    s.past_the_cards(1.0);
                    let all = |s: &Session| s.innings.order().iter().all(|g| g.build == build);
                    assert!(all(&s), "{players:?} {turn}");
                    // It is too late to choose again.
                    for other in [Build::Man, Build::Woman] {
                        s.input(Input::Side(other), 1.0);
                    }
                    assert!(s.build == build && all(&s));
                }
            }
        }
    }

    #[test]
    fn a_single_brings_the_other_batter_and_their_hand_to_face() {
        let mut met = 0;
        for seed in 0..240 {
            let Some((mut s, hit)) = hit_into_the_field(seed) else {
                continue;
            };
            let was = s.in_now();
            assert_eq!(was.map(|(k, _)| k), [0, 1]);
            let mut now = hit;
            while matches!(s.phase, Phase::Ball | Phase::Replay { .. }) {
                now += 0.05;
                s.tick(now);
                if s.played.is_none() && s.phase == Phase::Ball {
                    break;
                }
            }
            let first = s.before.log.first().map(|e| e.outcome);
            if matches!(first, Some(Outcome::Runs(1 | 3))) {
                assert_eq!(s.in_now(), [was[1], was[0]], "{seed}");
                assert_eq!(s.stance.hand, was[1].1.hand);
                met += 1;
            }
        }
        assert!(met > 3, "{met}");
    }

    /// A game of two overs whose batter has just been out, and when.
    fn a_wicket(players: Players) -> (Session, f64) {
        for seed in 0..40 {
            let mut s = Session::new(seed);
            s.input(Input::Players(players), 0.0);
            s.open(0.0);
            let mut now = 0.0;
            while s.innings.balls < 6 && s.phase != Phase::Over {
                now += 0.05;
                s.tick(now);
                if matches!(s.phase, Phase::NextBatter { .. }) {
                    return (s, now);
                }
            }
        }
        panic!("nobody was out");
    }

    #[test]
    fn a_new_batter_is_chosen_when_one_is_out_and_waited_for() {
        for players in [Players::One, Players::Two] {
            let (mut s, mut now) = a_wicket(players);
            let (runs, wickets, balls) = (s.innings.runs, s.innings.wickets, s.innings.balls);
            assert_eq!(wickets, 1);
            // A press meant for the replay does not send one in.
            s.input(Input::Go, now + 0.1);
            assert!(matches!(s.phase, Phase::NextBatter { .. }));
            for _ in 0..200 {
                now += 0.05;
                s.tick(now);
            }
            assert!(matches!(s.phase, Phase::NextBatter { .. }));
            s.input(Input::Batter(Batter::Anchor), now);
            s.input(Input::Hand(2, Hand::Left), now);
            s.input(Input::Go, now);
            assert_eq!(s.phase, Phase::Ball);
            assert_eq!(s.innings.guard(2).batter, Batter::Anchor);
            assert_eq!(s.stance.hand, Hand::Left);
            let now_at = (s.innings.runs, s.innings.wickets, s.innings.balls);
            assert_eq!(now_at, (runs, wickets, balls));
            // The next game opens as the menu has it.
            s.input(Input::Back, now);
            s.input(Input::New, now);
            s.input(Input::Go, now);
            s.past_the_cards(now);
            assert_eq!(s.innings.facing().batter, Batter::AllRounder);
            assert_eq!(s.stance.hand, Hand::Right);
        }
    }

    #[test]
    fn the_last_wicket_ends_it_with_nobody_to_choose() {
        let (mut s, mut now) = a_wicket(Players::One);
        s.innings.wickets = s.innings.format.wickets() - 1;
        s.input(Input::Go, now + 1.0);
        now += 1.0;
        s.innings.wickets += 1;
        s.next_ball(now);
        assert_eq!(s.phase, Phase::Over);
    }
}
