//! An innings as one word of text, to be put away and taken up again: who
//! bats, what they chase, and every ball so far.

use crate::batter::{Batter, Build, Guard};
use crate::delivery::{ATTACK, Style};
use crate::difficulty::Difficulty;
use crate::fielding;
use crate::innings::{Entry, Format, Innings};
use crate::play::{Extra, Outcome, RunOut};
use crate::rand::Rng;
use crate::running::End;
use crate::stance::Hand;
use crate::umpire::Dismissal;

/// What every innings of a match has in common.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Common {
    pub format: Format,
    pub build: Build,
    pub seed: u64,
}

fn list<T>(items: &[T], one: impl Fn(&T) -> String) -> String {
    items.iter().map(one).collect::<Vec<_>>().join(",")
}

fn each<T>(word: &str, one: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    let words = word.split(',').filter(|_| !word.is_empty());
    words.map(one).collect()
}

fn nth(style: &Style) -> usize {
    let same = |s: &Style| s.name == style.name;
    ATTACK.iter().position(same).unwrap_or(0)
}

/// `-` for nothing.
fn maybe<T>(word: &str, one: impl Fn(&str) -> Option<T>) -> Option<Option<T>> {
    if word == "-" {
        Some(None)
    } else {
        one(word).map(Some)
    }
}

fn or_dash(word: Option<String>) -> String {
    word.unwrap_or_else(|| "-".to_owned())
}

pub fn write(i: &Innings) -> String {
    [
        i.difficulty.name().to_owned(),
        or_dash(i.target.map(|t| t.to_string())),
        or_dash(i.chosen.map(|s| nth(s).to_string())),
        list(&i.order, |g| {
            let hand = if g.hand == Hand::Left { 'l' } else { 'r' };
            let batter = Batter::ALL.iter().position(|b| *b == g.batter);
            format!("{hand}{}", batter.unwrap_or(0))
        }),
        list(&i.log, ball),
        list(&i.wagon, |s| format!("{}:{}", s.angle, s.runs)),
    ]
    .join(";")
}

/// The innings `write` made `word` of, if it could be one. The balls to come
/// are drawn afresh.
pub fn read(word: &str, common: Common) -> Option<Innings> {
    let Common {
        format,
        build,
        seed,
    } = common;
    let parts: Vec<&str> = word.split(';').collect();
    let &[level, target, chosen, order, log, wagon] = parts.as_slice() else {
        return None;
    };
    let level = (Difficulty::ALL.into_iter()).find(|d| d.name() == level)?;
    let mut i = Innings::of(format, level, Hand::Right, seed);
    i.target = maybe(target, |t| t.parse().ok())?;
    i.chosen = maybe(chosen, |k| ATTACK.get(k.parse::<usize>().ok()?))?;
    let order = each(order, |g| {
        let hand = match g.get(..1)? {
            "l" => Hand::Left,
            "r" => Hand::Right,
            _ => return None,
        };
        let batter = *Batter::ALL.get(g.get(1..)?.parse::<usize>().ok()?)?;
        Some(Guard {
            hand,
            batter,
            build,
        })
    })?;
    if order.len() != i.order.len() {
        return None;
    }
    i.order = order;
    i.log = each(log, read_ball)?;
    i.wagon = each(wagon, |s| {
        let (angle, runs) = s.split_once(':')?;
        Some(fielding::Scored {
            angle: angle.parse().ok().filter(|a: &f32| a.is_finite())?,
            runs: runs.parse().ok()?,
        })
    })?;
    let (mut balls, mut wickets, mut runs) = (0usize, 0usize, 0u16);
    for e in &i.log {
        balls += usize::from(e.extra.is_none());
        wickets += usize::from(matches!(e.outcome, Outcome::Out(_)));
        runs = runs.checked_add(e.outcome.runs() + u16::from(e.extra.is_some()))?;
    }
    if balls > usize::from(format.balls()) || wickets > usize::from(format.wickets()) {
        return None;
    }
    (i.balls, i.wickets, i.runs) = (balls as u8, wickets as u8, runs);
    i.rng = Rng::new(seed ^ (i.log.len() as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    Some(i)
}

/// A ball: what came of it, any extra, who bowled it, who caught it, and who
/// was run out.
fn ball(e: &Entry) -> String {
    let came = match e.outcome {
        Outcome::Dot => "0".to_owned(),
        Outcome::Runs(n) => format!("r{n}"),
        Outcome::Four => "4".to_owned(),
        Outcome::Six => "6".to_owned(),
        Outcome::Out(Dismissal::Bowled) => "b".to_owned(),
        Outcome::Out(Dismissal::Lbw) => "l".to_owned(),
        Outcome::Out(Dismissal::Caught { by }) => format!("c{by}"),
        Outcome::Out(Dismissal::RunOut { runs }) => format!("u{runs}"),
    };
    let extra = match e.extra {
        None => "-",
        Some(Extra::NoBall) => "n",
        Some(Extra::Wide) => "w",
    };
    let run_out = e.run_out.map(|r| {
        let who = if r.striker { 's' } else { 'n' };
        let end = if r.end == End::Striker { 's' } else { 'b' };
        format!("{who}{end}")
    });
    let catcher = e.catcher.map(|c| c.replace(' ', "_"));
    let by = nth(e.by);
    [
        came,
        extra.to_owned(),
        by.to_string(),
        or_dash(catcher),
        or_dash(run_out),
    ]
    .join("/")
}

fn read_ball(word: &str) -> Option<Entry> {
    let parts: Vec<&str> = word.split('/').collect();
    let &[came, extra, by, catcher, run_out] = parts.as_slice() else {
        return None;
    };
    let outcome = match (came.get(..1)?, came.get(1..)?) {
        ("0", "") => Outcome::Dot,
        ("4", "") => Outcome::Four,
        ("6", "") => Outcome::Six,
        ("b", "") => Outcome::Out(Dismissal::Bowled),
        ("l", "") => Outcome::Out(Dismissal::Lbw),
        ("r", n) => Outcome::Runs(n.parse().ok()?),
        ("c", by) => Outcome::Out(Dismissal::Caught {
            by: by.parse().ok().filter(|&by: &usize| by < 11)?,
        }),
        ("u", n) => Outcome::Out(Dismissal::RunOut {
            runs: n.parse().ok()?,
        }),
        _ => return None,
    };
    let run_out = maybe(run_out, |r| {
        let (striker, end) = match r {
            "ss" => (true, End::Striker),
            "sb" => (true, End::Bowler),
            "ns" => (false, End::Striker),
            "nb" => (false, End::Bowler),
            _ => return None,
        };
        Some(RunOut { striker, end })
    })?;
    if run_out.is_some() != matches!(outcome, Outcome::Out(Dismissal::RunOut { .. })) {
        return None;
    }
    Some(Entry {
        outcome,
        extra: match extra {
            "-" => None,
            "n" => Some(Extra::NoBall),
            "w" => Some(Extra::Wide),
            _ => return None,
        },
        by: ATTACK.get(by.parse::<usize>().ok()?)?,
        catcher: maybe(catcher, |c| fielding::named(&c.replace('_', " ")))?,
        run_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::Bot;
    use crate::delivery::Release;
    use crate::innings::Status;
    use crate::stance::Stance;
    use glam::Vec2;

    #[test]
    fn an_innings_comes_back_ball_for_ball() {
        let mut seen = String::new();
        for seed in 0..60 {
            let format = Format {
                overs: 5,
                running: true,
            };
            let style = &ATTACK[seed as usize % 5];
            let mut i = Innings::defending(format, Difficulty::Hard, Hand::Right, style, seed);
            i.draw_order(Build::Woman);
            let mut bot = Bot::new(seed);
            let common = Common {
                format,
                build: Build::Woman,
                seed,
            };
            while i.status() == Status::Batting {
                let release = Release {
                    spot: Vec2::new(-0.2, 5.0),
                    grip: &i.style().grips[0],
                    action: Default::default(),
                    late: Some(0.05),
                };
                let d = i.release(release, 0.1);
                let stance = Stance::new(i.hand());
                bot.bat(&mut i, &d, stance);
                let word = write(&i);
                assert!(!word.contains([' ', '=']), "{word}");
                let back = read(&word, common).expect("it reads");
                assert_eq!(back.log, i.log);
                assert_eq!((back.runs, back.wickets), (i.runs, i.wickets));
                assert_eq!((back.balls, back.target), (i.balls, i.target));
                assert_eq!((back.order(), &back.wagon), (i.order(), &i.wagon));
                assert_eq!(back.crease(), i.crease());
                assert_eq!(back.style().name, i.style().name);
                assert_eq!(back.difficulty, i.difficulty);
                seen = word;
                // Cut short anywhere it is no innings, or a shorter one.
                for n in (0..seen.len()).step_by(7) {
                    if let Some(cut) = read(&seen[..n], common) {
                        assert!(cut.log.len() <= i.log.len());
                    }
                }
            }
        }
        assert!(seen.contains("/n/") || seen.contains(','), "{seen}");
    }
}
