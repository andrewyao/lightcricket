//! The sides: who you bat for, who bowls at you, and what each wears.

use game::rand::Rng;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Nation {
    #[default]
    Australia,
    England,
    India,
    NewZealand,
    Pakistan,
    SouthAfrica,
    SriLanka,
    WestIndies,
}

/// A side's shirt and trousers. The helmet matches the trousers.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Strip {
    pub shirt: [f32; 3],
    pub trousers: [f32; 3],
}

impl Nation {
    pub const ALL: [Nation; 8] = [
        Nation::Australia,
        Nation::England,
        Nation::India,
        Nation::NewZealand,
        Nation::Pakistan,
        Nation::SouthAfrica,
        Nation::SriLanka,
        Nation::WestIndies,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Nation::Australia => "Australia",
            Nation::England => "England",
            Nation::India => "India",
            Nation::NewZealand => "New Zealand",
            Nation::Pakistan => "Pakistan",
            Nation::SouthAfrica => "South Africa",
            Nation::SriLanka => "Sri Lanka",
            Nation::WestIndies => "West Indies",
        }
    }

    /// How the menu names it.
    pub fn slug(self) -> &'static str {
        match self {
            Nation::Australia => "australia",
            Nation::England => "england",
            Nation::India => "india",
            Nation::NewZealand => "new-zealand",
            Nation::Pakistan => "pakistan",
            Nation::SouthAfrica => "south-africa",
            Nation::SriLanka => "sri-lanka",
            Nation::WestIndies => "west-indies",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Nation> {
        Nation::ALL.into_iter().find(|n| n.slug() == slug)
    }

    pub fn strip(self) -> Strip {
        let (shirt, trousers) = match self {
            Nation::Australia => ([0.98, 0.8, 0.08], [0.02, 0.32, 0.18]),
            Nation::England => ([0.72, 0.06, 0.1], [0.04, 0.08, 0.26]),
            Nation::India => ([0.08, 0.33, 0.85], [0.04, 0.12, 0.42]),
            Nation::NewZealand => ([0.04, 0.04, 0.045], [0.03, 0.03, 0.035]),
            Nation::Pakistan => ([0.12, 0.62, 0.22], [0.02, 0.3, 0.12]),
            Nation::SouthAfrica => ([0.02, 0.36, 0.24], [0.9, 0.72, 0.1]),
            Nation::SriLanka => ([0.06, 0.16, 0.5], [0.95, 0.75, 0.1]),
            Nation::WestIndies => ([0.36, 0.06, 0.24], [0.22, 0.03, 0.14]),
        };
        Strip { shirt, trousers }
    }

    /// Too alike in the shirt to tell apart across a ground.
    fn clashes(self, other: Nation) -> bool {
        let (a, b) = (self.strip().shirt, other.strip().shirt);
        let d: f32 = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum();
        d.sqrt() < 0.3
    }

    /// A side, at random, to play `self`: never one dressed like it.
    pub fn rival(self, seed: u64) -> Nation {
        let pool: Vec<Nation> = Nation::ALL
            .into_iter()
            .filter(|&n| !self.clashes(n))
            .collect();
        let k = (Rng::new(seed).unit() * pool.len() as f32) as usize;
        pool[k.min(pool.len() - 1)]
    }
}

/// Who bats and who bowls.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sides {
    pub batting: Nation,
    pub fielding: Nation,
}

impl Sides {
    pub fn drawn(batting: Nation, seed: u64) -> Sides {
        Sides {
            batting,
            fielding: batting.rival(seed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_side_meets_every_side_it_can_be_told_from() {
        for ours in Nation::ALL {
            let met: std::collections::HashSet<_> =
                (0..400).map(|s| ours.rival(s).slug()).collect();
            assert!(!met.contains(ours.slug()), "{ours:?} never plays itself");
            for other in Nation::ALL {
                if !ours.clashes(other) {
                    assert!(met.contains(other.slug()), "{ours:?} meets {other:?}");
                }
            }
        }
    }

    #[test]
    fn slugs_name_one_side_each() {
        for n in Nation::ALL {
            assert_eq!(Nation::from_slug(n.slug()), Some(n));
        }
    }
}
