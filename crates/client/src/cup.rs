//! The knockout every match of one player's is part of: their side and seven
//! more, until one is left.

use game::rand::Rng;

use crate::nation::Nation;

/// As many as there can be, doubling, with the sides there are.
pub const SIDES: usize = 1 << (Nation::ALL.len() - 1).ilog2();
pub const ROUNDS: usize = SIDES.ilog2() as usize;
pub const NAMES: [&str; ROUNDS] = ["Quarter-final", "Semi-final", "Final"];

const DRAW: u64 = 0x7f4a_7c15_9e37_79b9;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Cup {
    /// As drawn: each plays the one beside it, and the player's is first.
    pub sides: [Nation; SIDES],
    /// What the matches nobody watches go by.
    pub seed: u64,
    /// How many rounds the player has won.
    pub round: usize,
    /// Whether the player has been knocked out.
    pub out: bool,
}

impl Cup {
    /// A draw for `ours`, with nobody in it dressed like them.
    pub fn drawn(ours: Nation, seed: u64) -> Cup {
        let first = ours.rival(seed);
        let mut rest: Vec<Nation> = ours.rivals().filter(|&n| n != first).collect();
        let mut rng = Rng::new(seed ^ DRAW);
        for k in (1..rest.len()).rev() {
            let with = (rng.unit() * (k + 1) as f32) as usize;
            rest.swap(k, with.min(k));
        }
        let mut sides = [ours; SIDES];
        sides[1] = first;
        sides[2..].copy_from_slice(&rest[..SIDES - 2]);
        Cup {
            sides,
            seed,
            round: 0,
            out: false,
        }
    }

    /// The same draw from its start.
    pub fn afresh(self, seed: u64) -> Cup {
        Cup {
            seed,
            round: 0,
            out: false,
            ..self
        }
    }

    pub fn champions(&self) -> bool {
        self.round == ROUNDS
    }

    /// Whether the player has a match to play.
    pub fn going(&self) -> bool {
        !self.out && !self.champions()
    }

    /// Takes in how the player's match went.
    pub fn played(&mut self, won: bool) {
        if won {
            self.round += 1;
        } else {
            self.out = true;
        }
    }

    /// Those left for round `k`, each to play the one beside it.
    pub fn left(&self, k: usize) -> Vec<Nation> {
        (0..k).fold(self.sides.to_vec(), |sides, round| {
            let ties = sides.as_chunks::<2>().0.iter().enumerate();
            ties.map(|(n, tie)| {
                let first = if n == 0 {
                    round < self.round
                } else {
                    let nth = (round * SIDES + n) as u64;
                    Rng::new(self.seed ^ (nth + 1).wrapping_mul(DRAW)).chance(0.5)
                };
                tie[usize::from(!first)]
            })
            .collect()
        })
    }

    /// How many rounds are over. Once the player is out they all are.
    pub fn over(&self) -> usize {
        if self.out { ROUNDS } else { self.round }
    }

    /// Who the player meets next, or met last.
    pub fn opponent(&self) -> Nation {
        self.left(self.round.min(ROUNDS - 1))[1]
    }

    /// The round the player is in, or got to.
    pub fn name(&self) -> &'static str {
        NAMES[self.round.min(ROUNDS - 1)]
    }

    /// The round and who it is against.
    pub fn tie(&self) -> String {
        format!("{} v {}", self.name(), self.opponent().name())
    }

    pub fn write(&self) -> String {
        let sides = self.sides.map(Nation::slug).join(",");
        format!("{sides};{};{}", self.seed, self.round)
    }

    /// What `write` made `word` of, if the player has a match to play in it.
    pub fn read(word: &str) -> Option<Cup> {
        let mut parts = word.split(';');
        let sides: Option<Vec<_>> = parts.next()?.split(',').map(Nation::from_slug).collect();
        let sides: [Nation; SIDES] = sides?.try_into().ok()?;
        let cup = Cup {
            sides,
            seed: parts.next()?.parse().ok()?,
            round: parts.next()?.parse().ok()?,
            out: false,
        };
        let twice = (1..SIDES).any(|k| sides[..k].contains(&sides[k]));
        (parts.next().is_none() && !twice && cup.round < ROUNDS).then_some(cup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_sides_meet_over_three_rounds_and_none_is_dressed_like_the_player_s() {
        assert_eq!((SIDES, ROUNDS), (8, 3));
        for ours in Nation::ALL {
            for seed in 0..50 {
                let cup = Cup::drawn(ours, seed);
                assert_eq!(cup.sides[0], ours);
                assert_eq!(Cup::read(&cup.write()), Some(cup), "all are different");
                let fits = |n: &Nation| ours.rivals().any(|r| r == *n);
                assert!(cup.sides[1..].iter().all(fits), "{cup:?}");
            }
        }
    }

    #[test]
    fn the_winner_of_each_match_meets_the_next_winner() {
        let mut met = std::collections::HashSet::new();
        for seed in 0..60 {
            let mut cup = Cup::drawn(Nation::India, seed);
            for round in 0..ROUNDS {
                let left = cup.left(round);
                assert_eq!(left.len(), SIDES >> round);
                assert_eq!(left[..2], [Nation::India, cup.opponent()]);
                let before = cup.left(round.saturating_sub(1));
                assert!(left.iter().all(|n| before.contains(n)));
                cup.played(true);
                assert_eq!(cup.left(round), left, "what is over stays");
            }
            assert!(cup.champions() && !cup.going());
            assert_eq!(cup.left(ROUNDS), [Nation::India]);
            met.insert(cup.opponent().slug());
        }
        assert!(met.len() > 4, "anyone may get to the final: {met:?}");
    }

    #[test]
    fn the_one_who_knocks_the_player_out_goes_on() {
        let mut cup = Cup::drawn(Nation::Pakistan, 4);
        cup.played(true);
        let by = cup.opponent();
        cup.played(false);
        assert!(!cup.going() && !cup.champions());
        assert_eq!((cup.opponent(), cup.name()), (by, "Semi-final"));
        assert_eq!(cup.left(2)[0], by);
        assert_eq!((cup.over(), cup.left(ROUNDS).len()), (ROUNDS, 1));
        let again = cup.afresh(9);
        assert!(again.going() && again.round == 0 && again.sides == cup.sides);
    }

    #[test]
    fn a_cup_that_makes_no_sense_is_not_read() {
        let line = Cup::drawn(Nation::India, 1).write();
        for bad in [
            String::new(),
            line.replacen("india", "australia", 1)
                .replacen("india", "x", 1)
                + ";1",
            line.replace(";0", ";3"),
            line.replacen("india", "atlantis", 1),
            "india,india,england,england,ireland,pakistan,zimbabwe,australia;1;0".to_owned(),
            "india,england;1;0".to_owned(),
        ] {
            assert_eq!(Cup::read(&bad), None, "{bad}");
        }
    }
}
