//! What a player finds as they left it: the menu's choices and their best
//! scores, as one line of `key=value` words.

use game::batter::{Build, Guard};
use game::difficulty::Difficulty;
use game::innings::Format;
use game::stance::Hand;

use crate::fixture::Play;
use crate::nation::Nation;
use crate::phone::timely;
use crate::session::{Input, Person, Phase, Players, Session};
use crate::spell::BOWLERS;

const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

/// The most runs made in a one-player game, by level and by length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bests {
    all: Vec<(Difficulty, u8, u16)>,
    /// With a game over, whether its score is in, and the best before it.
    counted: bool,
    before: Option<u16>,
}

impl Bests {
    pub fn get(&self, level: Difficulty, overs: u8) -> Option<u16> {
        let same = |&&(l, o, _): &&(Difficulty, u8, u16)| l == level && o == overs;
        self.all.iter().find(same).map(|&(.., runs)| runs)
    }

    fn add(&mut self, level: Difficulty, overs: u8, runs: u16) {
        if self.get(level, overs).is_none_or(|best| runs > best) {
            self.all.retain(|&(l, o, _)| (l, o) != (level, overs));
            self.all.push((level, overs, runs));
        }
    }

    /// Takes in the score of a one-player game that is over.
    pub fn record(&mut self, s: &Session) {
        if s.phase != Phase::Over || !s.lone_chase() {
            self.counted = false;
        } else if !self.counted {
            let (level, overs) = (s.innings.difficulty, s.innings.format.overs);
            self.before = self.get(level, overs);
            self.add(level, overs, s.innings.runs);
            self.counted = true;
        }
    }

    /// How the score of the game just over stands against the best before it.
    pub fn told(&self, s: &Session) -> String {
        if !self.counted {
            return String::new();
        }
        let made = s.innings.runs;
        match self.before {
            Some(best) if best > made => format!("You made {made}. Your best is {best}."),
            Some(best) if best == made => format!("You made {made}, the same as your best."),
            Some(best) => format!("You made {made}, a new best. It was {best}."),
            None => format!("You made {made}. That is your best so far."),
        }
    }
}

pub fn save(s: &Session, bests: &Bests) -> String {
    let players = match s.players {
        Players::One => 1,
        Players::Two => 2,
    };
    let view = match s.person {
        Person::First => "first",
        Person::Third => "third",
    };
    let mut line = format!(
        "players={players} nation={} side={} play={} open={} open2={} level={} overs={} view={view}",
        s.teams[0].slug(),
        side(s.build),
        play(s.play),
        openers(s.openers[0]),
        openers(s.openers[1]),
        s.difficulty.name(),
        s.format.overs,
    );
    let arm = match s.spell.action.arm {
        Hand::Left => "left",
        Hand::Right => "right",
    };
    let (bowler, _) = BOWLERS[s.spell.bowler];
    line.push_str(&format!(" bowler={bowler} arm={arm}"));
    if s.spell.action.around {
        line.push_str(" around=yes");
    }
    if let Some(lag) = s.lag {
        line.push_str(&format!(" lag={:.0}", lag * 1000.0));
    }
    for (level, overs, runs) in &bests.all {
        line.push_str(&format!(" best={}/{overs}/{runs}", level.name()));
    }
    line
}

/// Puts a saved `line` back into a fresh session. A word that makes no
/// sense is passed over.
pub fn restore(line: &str, s: &mut Session) -> Bests {
    let mut bests = Bests::default();
    for (key, value) in line.split_whitespace().filter_map(|w| w.split_once('=')) {
        if key == "best" {
            if let Some((level, overs, runs)) = best(value) {
                bests.add(level, overs, runs);
            }
        } else if let Some(two) = pair(value).filter(|_| key == "open") {
            s.openers[0] = two;
        } else if let Some(two) = pair(value).filter(|_| key == "open2") {
            s.openers[1] = two;
        } else if key == "hand" {
            // Saved when a player had one batter.
            s.openers[0][0].hand = match value {
                "left" => Hand::Left,
                _ => Hand::Right,
            };
        } else if let Some(i) = choice(key, value) {
            s.input(i, 0.0);
        }
    }
    bests
}

fn choice(key: &str, value: &str) -> Option<Input> {
    Some(match (key, value) {
        ("players", "1") => Input::Players(Players::One),
        ("players", "2") => Input::Players(Players::Two),
        // As it was saved before a player could do both.
        ("job", "bowl") | ("play", "bowl") => Input::Play(Play::Bowl),
        ("play", "both") => Input::Play(Play::Both),
        ("side", "male") => Input::Side(Build::Man),
        ("side", "female") => Input::Side(Build::Woman),
        ("bowler", _) => Input::Bowler(BOWLERS.iter().position(|b| b.0 == value)?),
        ("around", "yes") => Input::Around(true),
        ("arm", "left") => Input::Arm(Hand::Left),
        ("arm", "right") => Input::Arm(Hand::Right),
        ("nation", _) => Input::Nation(Nation::from_slug(value)?),
        ("level", _) => Input::Difficulty(level(value)?),
        ("view", "first") => Input::Person(Person::First),
        ("view", "third") => Input::Person(Person::Third),
        ("lag", _) => {
            let late = f32::from(value.parse::<i16>().ok()?) / 1000.0;
            Input::Lag(Some(late).filter(|&l| timely(l)))
        }
        ("overs", _) => Input::Overs(value.parse().ok()?),
        _ => return None,
    })
}

pub(crate) fn play(p: Play) -> &'static str {
    match p {
        Play::Bat => "bat",
        Play::Bowl => "bowl",
        Play::Both => "both",
    }
}

pub(crate) fn side(build: Build) -> &'static str {
    match build {
        Build::Man => "male",
        Build::Woman => "female",
    }
}

/// Two openers' hands as a word: `r/l` is a right-hander and a left-hander.
fn openers(two: [Guard; 2]) -> String {
    let hand = |g: Guard| if g.hand == Hand::Left { "l" } else { "r" };
    two.map(hand).join("/")
}

fn pair(word: &str) -> Option<[Guard; 2]> {
    let one = |w: &str| {
        let hand = match w.get(..1)? {
            "l" => Hand::Left,
            "r" => Hand::Right,
            _ => return None,
        };
        // A second letter was how each was built, when a side was mixed.
        matches!(w.get(1..)?, "" | "m" | "w").then(|| Guard {
            hand,
            ..Guard::default()
        })
    };
    let (a, b) = word.split_once('/')?;
    Some([one(a)?, one(b)?])
}

pub(crate) fn level(name: &str) -> Option<Difficulty> {
    LEVELS.into_iter().find(|l| l.name() == name)
}

fn best(value: &str) -> Option<(Difficulty, u8, u16)> {
    let mut parts = value.split('/');
    let level = level(parts.next()?)?;
    let overs = parts.next()?.parse().ok()?;
    let runs = parts.next()?.parse().ok()?;
    Format::OVERS
        .contains(&overs)
        .then_some((level, overs, runs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Batting;

    #[test]
    fn choices_and_bests_come_back() {
        let mut s = Session::new(1);
        for i in [
            Input::Players(Players::Two),
            Input::Nation(Nation::India),
            Input::Difficulty(Difficulty::Hard),
            Input::Overs(5),
            Input::Person(Person::Third),
            Input::Lag(Some(-0.042)),
            Input::Play(Play::Bowl),
            Input::Bowler(4),
            Input::Arm(Hand::Left),
            Input::Around(true),
        ] {
            s.input(i, 0.0);
        }
        s.input(Input::Side(Build::Woman), 0.0);
        s.openers[1][0].hand = Hand::Left;
        let mut bests = Bests::default();
        bests.add(Difficulty::Easy, 2, 31);
        bests.add(Difficulty::Hard, 5, 18);

        let mut back = Session::new(2);
        let found = restore(&save(&s, &bests), &mut back);

        assert_eq!(back.players, Players::Two);
        assert_eq!(back.teams[0], Nation::India);
        assert_eq!(back.openers, s.openers);
        assert_eq!(back.build, Build::Woman);
        assert_eq!(back.difficulty, Difficulty::Hard);
        assert_eq!(back.format.overs, 5);
        assert_eq!(back.person, Person::Third);
        assert_eq!(back.lag, Some(-0.042));
        assert_eq!(back.play, Play::Bowl);
        assert_eq!(back.spell.bowler, 4);
        assert_eq!(back.spell.action.arm, Hand::Left);
        assert!(back.spell.action.around);
        assert_eq!(found.get(Difficulty::Easy, 2), Some(31));
        assert_eq!(found.get(Difficulty::Hard, 5), Some(18));
        assert_eq!(found.get(Difficulty::Hard, 2), None);
    }

    #[test]
    fn a_line_saved_while_pulling_was_on_offer_clicks() {
        let mut s = Session::new(1);
        restore(
            "players=1 nation=india hand=left batting=pull level=Hard overs=5",
            &mut s,
        );
        assert_eq!(s.batting, Batting::Click);
        assert_eq!(s.difficulty, Difficulty::Hard);
        assert_eq!(s.openers[0][0].hand, Hand::Left);
    }

    #[test]
    fn a_line_saved_by_a_bowler_before_they_could_do_both_bowls() {
        let mut s = Session::new(1);
        restore("players=1 job=bowl", &mut s);
        assert_eq!(s.play, Play::Bowl);
        assert!(s.bowling());
    }

    #[test]
    fn openers_saved_when_a_side_was_mixed_keep_their_hands() {
        let mut s = Session::new(1);
        restore("open=lm/rw", &mut s);
        assert_eq!(s.openers[0].map(|g| g.hand), [Hand::Left, Hand::Right]);
        assert_eq!(s.build, Build::Man);
    }

    #[test]
    fn nonsense_leaves_a_fresh_session() {
        let line = "nation=atlantis lag=9000 overs=3 level= open=xx/rm open2=r play=golf best=Easy/3/9 best=Easy/2/-1 best=Easy \u{0}=";
        let mut s = Session::new(1);
        let bests = restore(line, &mut s);
        assert_eq!(bests, Bests::default());
        assert_eq!(save(&s, &bests), save(&Session::new(1), &bests));
    }

    #[test]
    fn only_a_finished_one_player_game_that_beats_the_best_counts() {
        let mut s = Session::new(1);
        let mut bests = Bests::default();
        s.innings.runs = 20;
        bests.record(&s);
        assert_eq!(bests.get(Difficulty::Easy, 2), None, "still in the menu");

        assert_eq!(bests.told(&s), "");
        let mut play = |s: &mut Session, runs: u16| {
            s.phase = Phase::Ball;
            bests.record(s);
            s.phase = Phase::Over;
            s.innings.runs = runs;
            // The result is up for a while.
            bests.record(s);
            bests.record(s);
            bests.told(s)
        };
        assert_eq!(play(&mut s, 20), "You made 20. That is your best so far.");
        assert_eq!(play(&mut s, 12), "You made 12. Your best is 20.");
        assert_eq!(play(&mut s, 20), "You made 20, the same as your best.");
        assert_eq!(play(&mut s, 22), "You made 22, a new best. It was 20.");
        assert_eq!(bests.get(Difficulty::Easy, 2), Some(22));

        s.innings.runs = 40;
        s.phase = Phase::Menu;
        s.input(Input::Players(Players::Two), 0.0);
        s.phase = Phase::Over;
        bests.record(&s);
        assert_eq!(bests.get(Difficulty::Easy, 2), Some(22), "two players");
        assert_eq!(bests.told(&s), "");
    }
}
