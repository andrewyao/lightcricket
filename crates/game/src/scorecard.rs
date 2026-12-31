//! The scorecard: what each batter and bowler has done, and who is in, all
//! worked out from the balls in the log.

use crate::delivery::Style;
use crate::innings::{BALLS_PER_OVER, Crease, Entry};
use crate::play::{Extra, Outcome};
use crate::running::End;
use crate::umpire::Dismissal;

/// How a batter has done.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Batted {
    pub runs: u16,
    /// Balls faced: a no-ball is one, and a wide is not.
    pub balls: u16,
    pub fours: u8,
    pub sixes: u8,
    pub out: Option<Fell>,
}

/// How a batter was out.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Fell {
    pub how: Dismissal,
    pub by: &'static Style,
    /// Where the fielder who caught it stood.
    pub catcher: Option<&'static str>,
}

impl Batted {
    const NEW: Batted = Batted {
        runs: 0,
        balls: 0,
        fours: 0,
        sixes: 0,
        out: None,
    };

    /// Out without a run.
    pub fn duck(&self) -> bool {
        self.out.is_some() && self.runs == 0
    }

    /// Their runs, as a scoreboard has them: starred while not out.
    pub fn score(&self) -> String {
        let star = if self.out.is_none() { "*" } else { "" };
        format!("{}{star}", self.runs)
    }
}

/// How a bowler has done.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Bowled {
    pub style: &'static Style,
    /// The balls that count.
    pub balls: u8,
    /// Whole overs with nothing charged to them.
    pub maidens: u8,
    pub runs: u16,
    /// A run out is nobody's.
    pub wickets: u8,
}

impl Bowled {
    /// Their overs, as a scoreboard has them: 1.2 is an over and two balls.
    pub fn overs(&self) -> String {
        overs(self.balls)
    }
}

/// `balls` in overs: 1.2 is an over and two balls, and 2 is two overs.
pub fn overs(balls: u8) -> String {
    match (balls / BALLS_PER_OVER, balls % BALLS_PER_OVER) {
        (whole, 0) => whole.to_string(),
        (whole, part) => format!("{whole}.{part}"),
    }
}

/// `log`, each ball with who was in for it, and then who is in now.
fn faced(log: &[Entry]) -> (Vec<(Crease, &Entry)>, Crease) {
    let mut at = Crease {
        facing: 0,
        other: 1,
    };
    let (mut next, mut balls) = (2, 0);
    let mut out = Vec::with_capacity(log.len());
    for e in log {
        out.push((at, e));
        match (e.run_out, e.outcome) {
            (Some(gone), _) => {
                let stays = if gone.striker { at.other } else { at.facing };
                at = match gone.end {
                    End::Striker => Crease {
                        facing: next,
                        other: stays,
                    },
                    End::Bowler => Crease {
                        facing: stays,
                        other: next,
                    },
                };
                next += 1;
            }
            (None, Outcome::Out(_)) => {
                at.facing = next;
                next += 1;
            }
            (None, Outcome::Runs(n)) if n % 2 == 1 => at = at.crossed(),
            _ => {}
        }
        if e.extra.is_none() {
            balls += 1;
            if balls % BALLS_PER_OVER == 0 {
                at = at.crossed();
            }
        }
    }
    (out, at)
}

impl Crease {
    fn crossed(self) -> Crease {
        Crease {
            facing: self.other,
            other: self.facing,
        }
    }
}

/// Who is in after `log`.
pub fn crease(log: &[Entry]) -> Crease {
    faced(log).1
}

/// Each batter who has come in, of a side of `side`.
pub fn batting(log: &[Entry], side: usize) -> Vec<Batted> {
    let (balls, _) = faced(log);
    let outs = log
        .iter()
        .filter(|e| matches!(e.outcome, Outcome::Out(_)))
        .count();
    let mut card = vec![Batted::NEW; outs + 2];
    for (at, e) in balls {
        let b = &mut card[at.facing];
        b.runs += e.outcome.runs();
        b.balls += u16::from(e.extra != Some(Extra::Wide));
        b.fours += u8::from(e.outcome == Outcome::Four);
        b.sixes += u8::from(e.outcome == Outcome::Six);
        if let Outcome::Out(how) = e.outcome {
            let gone = match e.run_out {
                Some(r) if !r.striker => at.other,
                _ => at.facing,
            };
            card[gone].out = Some(Fell {
                how,
                by: e.by,
                catcher: e.catcher,
            });
        }
    }
    card.truncate(side);
    card
}

/// Each bowler, in the order they came on.
pub fn bowling(log: &[Entry]) -> Vec<Bowled> {
    let mut card: Vec<Bowled> = Vec::new();
    // The over so far: its balls that count, and what it has cost.
    let (mut balls, mut cost) = (0, 0);
    for e in log {
        let k = card
            .iter()
            .position(|b| b.style.name == e.by.name)
            .unwrap_or_else(|| {
                card.push(Bowled {
                    style: e.by,
                    balls: 0,
                    maidens: 0,
                    runs: 0,
                    wickets: 0,
                });
                card.len() - 1
            });
        let b = &mut card[k];
        let runs = e.outcome.runs() + u16::from(e.extra.is_some());
        b.runs += runs;
        cost += runs;
        b.wickets += u8::from(
            matches!(e.outcome, Outcome::Out(how) if !matches!(how, Dismissal::RunOut { .. })),
        );
        if e.extra.is_none() {
            b.balls += 1;
            balls += 1;
        }
        if balls == BALLS_PER_OVER {
            b.maidens += u8::from(cost == 0);
            (balls, cost) = (0, 0);
        }
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batter::{Batter, Build, Guard};
    use crate::delivery::ATTACK;
    use crate::difficulty::Difficulty;
    use crate::innings::{Format, Innings, Status};
    use crate::play::RunOut;
    use crate::shot::{Key, Manner, Shot, ideal};
    use crate::stance::{Hand, Stance};

    fn ball(outcome: Outcome) -> Entry {
        Entry {
            outcome,
            extra: None,
            by: &ATTACK[0],
            catcher: None,
            run_out: None,
        }
    }

    const BOWLED: Outcome = Outcome::Out(Dismissal::Bowled);

    fn ran_out(runs: u8, striker: bool, end: End) -> Entry {
        Entry {
            run_out: Some(RunOut { striker, end }),
            ..ball(Outcome::Out(Dismissal::RunOut { runs }))
        }
    }

    /// Who faces and who does not after `log`, by letter.
    fn letters(log: &[Entry]) -> String {
        let c = crease(log);
        [c.facing, c.other]
            .map(|k| char::from(b'A' + k as u8))
            .iter()
            .collect()
    }

    #[test]
    fn an_odd_run_and_the_end_of_an_over_change_who_faces() {
        let dot = ball(Outcome::Dot);
        assert_eq!(letters(&[]), "AB");
        for (outcome, then) in [
            (Outcome::Dot, "AB"),
            (Outcome::Runs(1), "BA"),
            (Outcome::Runs(2), "AB"),
            (Outcome::Runs(3), "BA"),
            (Outcome::Four, "AB"),
            (Outcome::Six, "AB"),
        ] {
            assert_eq!(letters(&[ball(outcome)]), then, "{outcome:?}");
        }
        assert_eq!(letters(&[dot; 6]), "BA");
        let mut over = [dot; 6];
        over[5] = ball(Outcome::Runs(1));
        assert_eq!(letters(&over), "AB", "a single off the last ball");
        // A wide is not one of the over's.
        let mut over = [dot; 6];
        over[2].extra = Some(Extra::Wide);
        assert_eq!(letters(&over), "AB");
    }

    #[test]
    fn a_new_batter_faces_unless_the_over_is_done() {
        assert_eq!(letters(&[ball(BOWLED)]), "CB");
        assert_eq!(letters(&[ball(Outcome::Runs(1)), ball(BOWLED)]), "CA");
        let mut over = [ball(Outcome::Dot); 6];
        over[5] = ball(BOWLED);
        assert_eq!(letters(&over), "BC");
    }

    #[test]
    fn after_a_run_out_the_new_batter_is_at_the_broken_wicket() {
        assert_eq!(letters(&[ran_out(0, true, End::Bowler)]), "BC");
        assert_eq!(letters(&[ran_out(0, false, End::Striker)]), "CA");
        assert_eq!(letters(&[ran_out(0, true, End::Striker)]), "CB");
        assert_eq!(letters(&[ran_out(0, false, End::Bowler)]), "AC");
        let card = batting(&[ran_out(1, false, End::Bowler)], 4);
        assert_eq!((card[0].runs, card[0].out), (1, None));
        assert!(card[1].out.is_some() && card[1].duck() && card[1].balls == 0);
    }

    #[test]
    fn the_cards_read_as_a_scoreboard_does() {
        let wide = Entry {
            extra: Some(Extra::Wide),
            ..ball(Outcome::Dot)
        };
        let no_ball = Entry {
            extra: Some(Extra::NoBall),
            ..ball(Outcome::Four)
        };
        let log = [
            no_ball,
            wide,
            ball(Outcome::Six),
            ball(Outcome::Runs(1)),
            ball(BOWLED),
        ];
        let card = batting(&log, 4);
        let scores: Vec<_> = card.iter().map(Batted::score).collect();
        assert_eq!(scores, ["11*", "0", "0*"]);
        assert_eq!(card.iter().map(|b| b.balls).collect::<Vec<_>>(), [3, 1, 0]);
        assert_eq!((card[0].fours, card[0].sixes), (1, 1));
        assert!(card[1].duck() && !card[2].duck());
        let [b] = bowling(&log)[..] else {
            panic!("one bowler")
        };
        assert_eq!((b.overs().as_str(), b.runs, b.wickets), ("0.3", 13, 1));
        assert_eq!([6, 8, 60].map(overs), ["1", "1.2", "10"]);
    }

    #[test]
    fn a_maiden_is_an_over_with_nothing_off_it() {
        let dot = ball(Outcome::Dot);
        assert_eq!(bowling(&[dot; 5])[0].maidens, 0);
        assert_eq!(bowling(&[dot; 6])[0].maidens, 1);
        let mut over = vec![dot; 7];
        over[3].extra = Some(Extra::Wide);
        assert_eq!(bowling(&over)[0].maidens, 0);
        // A run out is no bowler's wicket.
        assert_eq!(bowling(&[ran_out(0, true, End::Bowler)])[0].wickets, 0);
    }

    /// Innings hit about and run hard, with batters of both hands.
    fn played(seed: u64, mut each: impl FnMut(&Innings)) {
        let format = Format {
            overs: 5,
            running: true,
        };
        let mut i = Innings::setting(format, Difficulty::Medium, Hand::Right, seed);
        i.draw_order(Build::Man);
        while i.status() == Status::Batting {
            let hand = i.hand();
            let stance = Stance::new(hand);
            let d = i.bowl();
            let shot = ideal(&d.flight, &stance).map(|(at, _)| Shot {
                how: Manner::FULL,
                key: Key::Any,
                soft: false,
                pressed: at + 0.05 * (i.log.len() % 4) as f32,
            });
            let mut p = i.play(&d, stance, shot);
            let mut calls = Vec::new();
            for _ in 0..(seed + i.log.len() as u64) % 4 {
                let last = p.legs.last().map(|l| l.halfway() + 0.01);
                calls.push(last.unwrap_or(p.bat.unwrap_or(0.0) + 0.4));
                i.call(&mut p, &calls);
            }
            each(&i);
        }
    }

    #[test]
    fn after_every_ball_the_cards_add_up_to_the_score() {
        let [mut run_outs, mut caught] = [0; 2];
        for seed in 0..60 {
            played(seed, |i| {
                let (bat, bowl) = (i.batting_card(), i.bowling_card());
                let runs: u16 = bat.iter().map(|b| b.runs).sum();
                assert_eq!(runs + i.extras(), i.runs);
                assert_eq!(bowl.iter().map(|b| b.runs).sum::<u16>(), i.runs);
                assert_eq!(bowl.iter().map(|b| b.balls).sum::<u8>(), i.balls);
                let fell = bat.iter().filter_map(|b| b.out);
                assert_eq!(fell.clone().count(), usize::from(i.wickets));
                let ran = fell
                    .filter(|f| matches!(f.how, Dismissal::RunOut { .. }))
                    .count();
                let taken = bowl.iter().map(|b| usize::from(b.wickets)).sum::<usize>();
                assert_eq!(taken + ran, usize::from(i.wickets));
                // The two who are in are not out, and differ.
                let c = i.crease();
                assert_ne!(c.facing, c.other);
                for k in [c.facing, c.other] {
                    assert!(bat.get(k).is_none_or(|b| b.out.is_none()));
                }
                let last = i.log.last().expect("a ball");
                run_outs += usize::from(last.run_out.is_some());
                caught += usize::from(last.catcher.is_some());
                assert_eq!(
                    last.run_out.is_some(),
                    matches!(last.outcome, Outcome::Out(Dismissal::RunOut { .. }))
                );
            });
        }
        assert!(run_outs > 20 && caught > 10, "{run_outs} {caught}");
    }

    #[test]
    fn a_ball_is_bowled_to_whoever_faces() {
        let mut i = Innings::new(Difficulty::Easy, Hand::Right, 3);
        let left = Guard {
            hand: Hand::Left,
            batter: Batter::Hitter,
            build: Build::Woman,
        };
        i.take_guard(1, left);
        let usual = i.tolerance();
        assert_eq!(i.hand(), Hand::Right);
        let field = i.bowl().field;
        i.log.push(ball(Outcome::Runs(1)));
        assert_eq!(i.facing(), left);
        assert_ne!(i.tolerance().power, usual.power);
        let turned = i.bowl().field;
        let over = |f: &[crate::fielding::Fielder; 11]| f.iter().map(|f| f.at.x).sum::<f32>();
        assert!(over(&field) * over(&turned) < 0.0, "the field changes over");
    }

    #[test]
    fn a_computer_s_side_bats_with_either_hand_and_its_draw_changes_no_ball() {
        let side = |seed| {
            let mut i = Innings::new(Difficulty::Easy, Hand::Right, seed);
            i.draw_order(Build::Woman);
            i
        };
        let all: Vec<Guard> = (0..40).flat_map(|n| side(n).order().to_vec()).collect();
        let share =
            |f: fn(&Guard) -> bool| all.iter().filter(|g| f(g)).count() as f32 / all.len() as f32;
        assert!((0.25..0.45).contains(&share(|g| g.hand == Hand::Left)));
        assert!(all.iter().all(|g| g.build == Build::Woman));
        let seed = (0..).find(|&n| side(n).hand() == Hand::Right).expect("one");
        let plain = Innings::new(Difficulty::Easy, Hand::Right, seed).bowl();
        assert_eq!(side(seed).bowl(), plain);
    }
}
