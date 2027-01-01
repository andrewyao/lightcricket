//! A match left unfinished, as one line of `key=value` words, so that it can be
//! gone back to after the page is closed.

use game::batter::Build;
use game::book::{self, Common};
use game::delivery::Action;
use game::difficulty::Difficulty;
use game::innings::{BALLS_PER_OVER, Format, Innings, Status};
use game::stance::Hand;

use crate::cup::Cup;
use crate::fixture::{self, Play, Players, Team, Who};
use crate::nation::Nation;
use crate::saved::{level, play, side};

/// Everything a match needs to go on. With no ball bowled in its first innings
/// it is the next of a knockout, not yet begun.
#[derive(Clone, Debug)]
pub struct Match {
    pub players: Players,
    pub play: Play,
    /// Whose side bats first.
    pub first: Team,
    /// Which innings it is up to.
    pub turn: usize,
    pub teams: [Nation; 2],
    /// The knockout it is part of, for one player.
    pub cup: Option<Cup>,
    pub level: Difficulty,
    pub action: Action,
    pub common: Common,
    /// The innings before this one, and this one.
    pub done: Vec<Innings>,
    pub innings: Innings,
}

fn yes(is: bool) -> &'static str {
    if is { "yes" } else { "no" }
}

impl Match {
    /// Whether it is still to begin.
    pub fn due(&self) -> bool {
        self.cup.is_some() && self.turn == 0 && self.innings.log.is_empty()
    }

    /// The round and the score, for the button that goes back to it.
    pub fn score(&self) -> String {
        let round = match self.cup {
            Some(cup) if self.due() => return cup.tie(),
            // The first is not spoken of until it is won.
            Some(cup) if cup.round > 0 => format!("{} · ", cup.name()),
            _ => String::new(),
        };
        let turns = fixture::turns(self.players, self.play, self.first);
        let bats = self.teams[turns[self.turn].side as usize];
        let i = &self.innings;
        let (overs, balls) = (i.balls / BALLS_PER_OVER, i.balls % BALLS_PER_OVER);
        let (code, of) = (bats.code(), self.common.format.overs);
        format!(
            "{round}{code} {}/{} · {overs}.{balls}/{of} ov",
            i.runs, i.wickets
        )
    }

    pub fn write(&self) -> String {
        let Common {
            format,
            build,
            seed,
        } = self.common;
        let mut line = format!(
            "v=1 players={} play={} first={} turn={} nation={} rival={} side={} level={} \
             overs={} running={} left={} around={} seed={seed}",
            self.players as u8 + 1,
            play(self.play),
            self.first as u8 + 1,
            self.turn,
            self.teams[0].slug(),
            self.teams[1].slug(),
            side(build),
            self.level.name(),
            format.overs,
            yes(format.running),
            yes(self.action.arm == Hand::Left),
            yes(self.action.around),
        );
        if let Some(cup) = self.cup {
            line.push_str(&format!(" cup={}", cup.write()));
        }
        for i in self.done.iter().chain([&self.innings]) {
            line.push_str(&format!(" innings={}", book::write(i)));
        }
        line
    }

    /// The match `write` made `line` of. If any of it makes no sense there is
    /// none.
    pub fn read(line: &str) -> Option<Match> {
        let words: Vec<(&str, &str)> = line
            .split_whitespace()
            .map(|w| w.split_once('='))
            .collect::<Option<_>>()?;
        let word = |key: &str| words.iter().find(|w| w.0 == key).map(|w| w.1);
        let is = |key: &str| match word(key)? {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        };
        let one_of_two = |key: &str| match word(key)? {
            "1" => Some(true),
            "2" => Some(false),
            _ => None,
        };
        if word("v")? != "1" {
            return None;
        }
        let players = if one_of_two("players")? {
            Players::One
        } else {
            Players::Two
        };
        let first = if one_of_two("first")? {
            Team::First
        } else {
            Team::Second
        };
        let plays = [Play::Bat, Play::Bowl, Play::Both];
        let named = word("play")?;
        let play = plays.into_iter().find(|&p| play(p) == named)?;
        let named = word("side")?;
        let builds = [Build::Man, Build::Woman];
        let build = builds.into_iter().find(|&b| side(b) == named)?;
        let teams = [
            Nation::from_slug(word("nation")?)?,
            Nation::from_slug(word("rival")?)?,
        ];
        // One kept before there were knockouts has none, and plays on.
        let cup = match word("cup") {
            Some(c) => Some(Cup::read(c)?),
            None => None,
        };
        let drawn = |c: Cup| players == Players::One && teams == [c.sides[0], c.opponent()];
        if !cup.is_none_or(drawn) {
            return None;
        }
        let overs = word("overs")?.parse().ok()?;
        let format = Format {
            overs,
            running: is("running")?,
        };
        let common = Common {
            format,
            build,
            seed: word("seed")?.parse().ok()?,
        };
        let arm = if is("left")? { Hand::Left } else { Hand::Right };
        let action = Action {
            arm,
            around: is("around")?,
        };
        let turn: usize = word("turn")?.parse().ok()?;
        let turns = fixture::turns(players, play, first);
        if teams[0] == teams[1] || !Format::OVERS.contains(&overs) || turn >= turns.len() {
            return None;
        }
        let mut done: Vec<Innings> = words
            .iter()
            .filter(|w| w.0 == "innings")
            .map(|w| book::read(w.1, common))
            .collect::<Option<_>>()?;
        let innings = done.pop()?;
        // As many as have been played, bowled by whoever was to, and over.
        let fits = done.len() == turn
            && turns
                .iter()
                .zip(done.iter().chain([&innings]))
                .all(|(t, i)| i.bowled_by_player() == (t.bowl != Who::Computer))
            && done.iter().all(|i| i.status() != Status::Batting);
        fits.then_some(Match {
            players,
            play,
            first,
            turn,
            teams,
            cup,
            level: level(word("level")?)?,
            action,
            common,
            done,
            innings,
        })
    }
}
