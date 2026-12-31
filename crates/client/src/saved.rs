//! What a player finds as they left it: the menu's choices and their best
//! scores, as one line of `key=value` words.

use game::difficulty::Difficulty;
use game::innings::Format;
use game::stance::Hand;

use crate::nation::Nation;
use crate::phone::timely;
use crate::session::{Input, Job, Person, Phase, Players, Session};
use crate::spell::BOWLERS;

const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

/// The most runs made in a one-player game, by level and by length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bests(Vec<(Difficulty, u8, u16)>);

impl Bests {
    pub fn get(&self, level: Difficulty, overs: u8) -> Option<u16> {
        let same = |&&(l, o, _): &&(Difficulty, u8, u16)| l == level && o == overs;
        self.0.iter().find(same).map(|&(.., runs)| runs)
    }

    fn add(&mut self, level: Difficulty, overs: u8, runs: u16) {
        if self.get(level, overs).is_none_or(|best| runs > best) {
            self.0.retain(|&(l, o, _)| (l, o) != (level, overs));
            self.0.push((level, overs, runs));
        }
    }

    /// Takes in the score of a one-player game that is over.
    pub fn record(&mut self, s: &Session) {
        if s.phase == Phase::Over && s.first.is_none() && !s.bowling() {
            self.add(s.innings.difficulty, s.innings.format.overs, s.innings.runs);
        }
    }
}

pub fn save(s: &Session, bests: &Bests) -> String {
    let hand = match s.hands[0] {
        Hand::Left => "left",
        Hand::Right => "right",
    };
    let players = match s.players {
        Players::One => 1,
        Players::Two => 2,
    };
    let view = match s.person {
        Person::First => "first",
        Person::Third => "third",
    };
    let mut line = format!(
        "players={players} nation={} hand={hand} level={} overs={} view={view}",
        s.match_sides().batting.slug(),
        s.difficulty.name(),
        s.format.overs,
    );
    if s.job() == Job::Bowl {
        line.push_str(" job=bowl");
    }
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
    for (level, overs, runs) in &bests.0 {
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
        ("job", "bowl") => Input::Job(Job::Bowl),
        ("bowler", _) => Input::Bowler(BOWLERS.iter().position(|b| b.0 == value)?),
        ("around", "yes") => Input::Around(true),
        ("arm", "left") => Input::Arm(Hand::Left),
        ("arm", "right") => Input::Arm(Hand::Right),
        ("hand", "left") => Input::Hand(Hand::Left),
        ("hand", "right") => Input::Hand(Hand::Right),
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

fn level(name: &str) -> Option<Difficulty> {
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
            Input::Hand(Hand::Left),
            Input::Difficulty(Difficulty::Hard),
            Input::Overs(5),
            Input::Person(Person::Third),
            Input::Lag(Some(-0.042)),
            Input::Job(Job::Bowl),
            Input::Bowler(4),
            Input::Arm(Hand::Left),
            Input::Around(true),
        ] {
            s.input(i, 0.0);
        }
        let mut bests = Bests::default();
        bests.add(Difficulty::Easy, 2, 31);
        bests.add(Difficulty::Hard, 5, 18);

        let mut back = Session::new(2);
        let found = restore(&save(&s, &bests), &mut back);

        assert_eq!(back.players, Players::Two);
        assert_eq!(back.match_sides().batting, Nation::India);
        assert_eq!(back.hands[0], Hand::Left);
        assert_eq!(back.difficulty, Difficulty::Hard);
        assert_eq!(back.format.overs, 5);
        assert_eq!(back.person, Person::Third);
        assert_eq!(back.lag, Some(-0.042));
        assert_eq!(back.job(), Job::Bowl);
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
    }

    #[test]
    fn nonsense_leaves_a_fresh_session() {
        let line = "nation=atlantis lag=9000 overs=3 level= hand best=Easy/3/9 best=Easy/2/-1 best=Easy \u{0}=";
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

        s.phase = Phase::Over;
        bests.record(&s);
        s.innings.runs = 12;
        bests.record(&s);
        assert_eq!(bests.get(Difficulty::Easy, 2), Some(20));

        s.innings.runs = 40;
        s.first = Some(s.innings.clone());
        bests.record(&s);
        assert_eq!(bests.get(Difficulty::Easy, 2), Some(20), "two players");
    }
}
