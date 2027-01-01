//! The sides: who you bat for, who bowls at you, and what each wears.

use game::rand::Rng;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Nation {
    Afghanistan,
    #[default]
    Australia,
    Bangladesh,
    England,
    India,
    Ireland,
    NewZealand,
    Pakistan,
    SouthAfrica,
    SriLanka,
    WestIndies,
    Zimbabwe,
}

/// A side's shirt and trousers. The helmet matches the trousers.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Strip {
    pub shirt: [f32; 3],
    pub trousers: [f32; 3],
}

impl Nation {
    pub const ALL: [Nation; 12] = [
        Nation::Afghanistan,
        Nation::Australia,
        Nation::Bangladesh,
        Nation::England,
        Nation::India,
        Nation::Ireland,
        Nation::NewZealand,
        Nation::Pakistan,
        Nation::SouthAfrica,
        Nation::SriLanka,
        Nation::WestIndies,
        Nation::Zimbabwe,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Nation::Afghanistan => "Afghanistan",
            Nation::Australia => "Australia",
            Nation::Bangladesh => "Bangladesh",
            Nation::England => "England",
            Nation::India => "India",
            Nation::Ireland => "Ireland",
            Nation::NewZealand => "New Zealand",
            Nation::Pakistan => "Pakistan",
            Nation::SouthAfrica => "South Africa",
            Nation::SriLanka => "Sri Lanka",
            Nation::WestIndies => "West Indies",
            Nation::Zimbabwe => "Zimbabwe",
        }
    }

    /// How a scoreboard names it.
    pub fn code(self) -> &'static str {
        match self {
            Nation::Afghanistan => "AFG",
            Nation::Australia => "AUS",
            Nation::Bangladesh => "BAN",
            Nation::England => "ENG",
            Nation::India => "IND",
            Nation::Ireland => "IRE",
            Nation::NewZealand => "NZ",
            Nation::Pakistan => "PAK",
            Nation::SouthAfrica => "SA",
            Nation::SriLanka => "SL",
            Nation::WestIndies => "WI",
            Nation::Zimbabwe => "ZIM",
        }
    }

    /// How the menu names it.
    pub fn slug(self) -> &'static str {
        match self {
            Nation::Afghanistan => "afghanistan",
            Nation::Australia => "australia",
            Nation::Bangladesh => "bangladesh",
            Nation::England => "england",
            Nation::India => "india",
            Nation::Ireland => "ireland",
            Nation::NewZealand => "new-zealand",
            Nation::Pakistan => "pakistan",
            Nation::SouthAfrica => "south-africa",
            Nation::SriLanka => "sri-lanka",
            Nation::WestIndies => "west-indies",
            Nation::Zimbabwe => "zimbabwe",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Nation> {
        Nation::ALL.into_iter().find(|n| n.slug() == slug)
    }

    pub fn strip(self) -> Strip {
        let (shirt, trousers) = match self {
            Nation::Afghanistan => ([0.02, 0.27, 0.7], [0.68, 0.05, 0.09]),
            Nation::Australia => ([0.98, 0.8, 0.08], [0.02, 0.32, 0.18]),
            Nation::Bangladesh => ([0.0, 0.4, 0.28], [0.76, 0.07, 0.12]),
            Nation::England => ([0.72, 0.06, 0.1], [0.04, 0.08, 0.26]),
            Nation::India => ([0.08, 0.33, 0.85], [0.04, 0.12, 0.42]),
            Nation::Ireland => ([0.36, 0.78, 0.28], [0.03, 0.09, 0.24]),
            Nation::NewZealand => ([0.04, 0.04, 0.045], [0.03, 0.03, 0.035]),
            Nation::Pakistan => ([0.12, 0.62, 0.22], [0.02, 0.3, 0.12]),
            Nation::SouthAfrica => ([0.02, 0.36, 0.24], [0.9, 0.72, 0.1]),
            Nation::SriLanka => ([0.06, 0.16, 0.5], [0.95, 0.75, 0.1]),
            Nation::WestIndies => ([0.36, 0.06, 0.24], [0.22, 0.03, 0.14]),
            Nation::Zimbabwe => ([0.84, 0.09, 0.07], [0.5, 0.03, 0.03]),
        };
        Strip { shirt, trousers }
    }

    /// Too alike in the shirt to tell apart across a ground.
    fn clashes(self, other: Nation) -> bool {
        let (a, b) = (self.strip().shirt, other.strip().shirt);
        let d: f32 = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum();
        d.sqrt() < 0.3
    }

    /// Every side that can play `self`: none dressed like it.
    pub fn rivals(self) -> impl Iterator<Item = Nation> {
        Nation::ALL.into_iter().filter(move |&n| !self.clashes(n))
    }

    /// One of `rivals`, at random.
    pub fn rival(self, seed: u64) -> Nation {
        let pool: Vec<Nation> = self.rivals().collect();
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

    #[test]
    fn both_menu_lists_offer_every_side_in_order() {
        let page = include_str!("../index.html");
        for list in ["nation", "nation2"] {
            let from = page.find(&format!("<select id=\"{list}\">")).unwrap();
            let to = from + page[from..].find("</select>").unwrap();
            let offered: Vec<_> = page[from..to]
                .lines()
                .filter(|l| l.contains("<option"))
                .map(str::trim)
                .collect();
            let sides = Nation::ALL
                .map(|n| format!("<option value=\"{}\">{}</option>", n.slug(), n.name()));
            assert_eq!(offered, sides, "{list}");
        }
    }
}
