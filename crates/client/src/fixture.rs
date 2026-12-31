//! A match as a list of turns: whose side bats in each, who does the batting
//! and the bowling, and how it is won.

use game::innings::{Innings, Status};

/// What a player came to do.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Play {
    #[default]
    Bat,
    Bowl,
    Both,
}

/// One player, or two taking turns.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Players {
    #[default]
    One,
    Two,
}

/// The two sides: Player 1's, and the other, which is Player 2's if there is
/// one.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Team {
    First,
    Second,
}

impl Team {
    pub fn other(self) -> Team {
        match self {
            Team::First => Team::Second,
            Team::Second => Team::First,
        }
    }
}

/// Who does something: the computer, or the player of a side.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Who {
    Computer,
    Player(Team),
}

/// One innings of a match.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// Whose side bats.
    pub side: Team,
    pub bat: Who,
    pub bowl: Who,
}

impl Turn {
    /// The player who plays it.
    pub fn player(self) -> Team {
        match (self.bat, self.bowl) {
            (Who::Player(t), _) | (_, Who::Player(t)) => t,
            _ => Team::First,
        }
    }
}

/// The innings of a match, in order, with `first` batting first after a toss.
/// Without one Player 1 plays first.
pub fn turns(players: Players, play: Play, first: Team) -> Vec<Turn> {
    let bats = |side| Turn {
        side,
        bat: Who::Player(side),
        bowl: Who::Computer,
    };
    let bowled_to = |side: Team| Turn {
        side,
        bat: Who::Computer,
        bowl: Who::Player(side.other()),
    };
    let (one, two) = (Team::First, Team::Second);
    match (players, play) {
        (Players::One, Play::Bat) => vec![bats(one)],
        (Players::One, Play::Bowl) => vec![bowled_to(two)],
        (Players::One, Play::Both) => [first, first.other()]
            .map(|side| {
                if side == one {
                    bats(side)
                } else {
                    bowled_to(side)
                }
            })
            .to_vec(),
        (Players::Two, Play::Bat) => vec![bats(one), bats(two)],
        (Players::Two, Play::Bowl) => vec![bowled_to(two), bowled_to(one)],
        (Players::Two, Play::Both) => {
            let last = first.other();
            vec![bats(first), bats(last), bowled_to(first), bowled_to(last)]
        }
    }
}

/// What `team` has made in the innings of `turns` that are `done`.
pub fn total(turns: &[Turn], done: &[Innings], team: Team) -> u16 {
    turns
        .iter()
        .zip(done)
        .filter(|(turn, _)| turn.side == team)
        .map(|(_, i)| i.runs)
        .sum()
}

/// What the side that bats last has to make to win, once the rest is `done`.
/// Nothing, if it has enough already. A lone innings chases what the level
/// sets, and is not one of these.
pub fn chase(turns: &[Turn], done: &[Innings]) -> Option<u16> {
    let last = turns.last().filter(|_| turns.len() > 1)?;
    (done.len() + 1 == turns.len()).then(|| {
        let [theirs, ours] = [last.side.other(), last.side].map(|team| total(turns, done, team));
        (theirs + 1).saturating_sub(ours)
    })
}

/// How a match of more than one innings came out.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Won {
    Tie,
    /// By runs, the other side having batted last.
    Runs(Team, u16),
    /// By an innings and some runs: ahead without batting again.
    Innings(Team, u16),
    /// The last innings' chase, with so many wickets in hand.
    Wickets(Team, u8),
}

impl Won {
    pub fn team(self) -> Option<Team> {
        match self {
            Won::Tie => None,
            Won::Runs(t, _) | Won::Innings(t, _) | Won::Wickets(t, _) => Some(t),
        }
    }
}

/// How the match stands won, if it does. Only for one of more than one innings.
pub fn won(turns: &[Turn], done: &[Innings]) -> Option<Won> {
    let last = turns.last().filter(|_| turns.len() > 1)?;
    let [theirs, ours] = [last.side.other(), last.side].map(|team| total(turns, done, team));
    if chase(turns, done) == Some(0) {
        return Some(Won::Innings(last.side, ours - theirs));
    }
    let end = done.get(turns.len() - 1)?;
    Some(match end.status() {
        Status::Won => Won::Wickets(last.side, end.format.wickets() - end.wickets),
        _ if theirs == ours => Won::Tie,
        _ => Won::Runs(last.side.other(), theirs - ours),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use game::difficulty::Difficulty;
    use game::innings::Format;
    use game::stance::Hand;

    fn made(runs: u16, target: Option<u16>) -> Innings {
        let mut i = Innings::setting(Format::default(), Difficulty::Easy, Hand::Right, 0);
        (i.runs, i.target, i.balls) = (runs, target, i.format.balls());
        i
    }

    const TEAMS: [Team; 2] = [Team::First, Team::Second];
    const PLAYS: [Play; 3] = [Play::Bat, Play::Bowl, Play::Both];

    #[test]
    fn each_side_bats_as_often_and_a_player_is_in_every_turn() {
        for players in [Players::One, Players::Two] {
            for play in PLAYS {
                for first in TEAMS {
                    let turns = turns(players, play, first);
                    let bats = |t| turns.iter().filter(|x| x.side == t).count();
                    if turns.len() > 1 {
                        assert_eq!(bats(Team::First), bats(Team::Second), "{turns:?}");
                    }
                    for t in &turns {
                        let two = [t.bat, t.bowl];
                        let people = two.iter().filter(|w| **w != Who::Computer).count();
                        assert_eq!(people, 1, "one plays at a time: {t:?}");
                        // Batters are the side's own, bowlers the other's.
                        assert!(t.bat == Who::Computer || t.bat == Who::Player(t.side));
                        assert!(t.bowl == Who::Computer || t.bowl == Who::Player(t.side.other()));
                    }
                    let both = play == Play::Both;
                    assert!(!both || turns[0].side == first);
                }
            }
        }
    }

    #[test]
    fn two_who_do_both_each_bat_once_and_bowl_once() {
        let turns = turns(Players::Two, Play::Both, Team::Second);
        assert_eq!(turns.len(), 4);
        for t in TEAMS {
            let n = |f: fn(&Turn) -> Who| turns.iter().filter(|x| f(x) == Who::Player(t)).count();
            assert_eq!([n(|x| x.bat), n(|x| x.bowl)], [1, 1], "{t:?}");
        }
    }

    #[test]
    fn the_last_side_in_chases_what_it_is_behind() {
        let turns = turns(Players::Two, Play::Both, Team::First);
        let done = [30, 25, 20].map(|r| made(r, None));
        assert_eq!(chase(&turns, &done[..2]), None, "not the last yet");
        assert_eq!(chase(&turns, &done), Some(26));
        assert_eq!(won(&turns, &done), None);
        let end = |runs| {
            let mut all = done.to_vec();
            all.push(made(runs, Some(26)));
            won(&turns, &all)
        };
        assert_eq!(end(25), Some(Won::Tie));
        assert_eq!(end(20), Some(Won::Runs(Team::First, 5)));
        assert_eq!(end(27), Some(Won::Wickets(Team::Second, 10)));
    }

    #[test]
    fn a_side_far_enough_ahead_need_not_bat_again() {
        let turns = turns(Players::Two, Play::Both, Team::First);
        let done = [10, 40, 12].map(|r| made(r, None));
        assert_eq!(chase(&turns, &done), Some(0));
        assert_eq!(won(&turns, &done), Some(Won::Innings(Team::Second, 18)));
        // Level is not ahead.
        let done = [10, 40, 30].map(|r| made(r, None));
        assert_eq!(chase(&turns, &done), Some(1));
        assert_eq!(won(&turns, &done), None);
    }

    #[test]
    fn a_lone_innings_has_no_other_to_chase() {
        let turns = turns(Players::One, Play::Bat, Team::First);
        assert_eq!(chase(&turns, &[]), None);
        assert_eq!(won(&turns, &[made(9, Some(12))]), None);
    }
}
