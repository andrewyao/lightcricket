//! The field: who stands where, who catches it, and who stops it.

use std::f32::consts::{PI, TAU};

use glam::{FloatExt, Vec2, Vec3};

use crate::ball::Flight;
use crate::delivery::{Action, Bowler, Grip};
use crate::ground::{self, PITCH, ROPE};
use crate::rand::Rng;
use crate::stance::Hand;

/// What a fielder is there for, and so whether the field moves them.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Keeper,
    /// In the follow-through.
    Bowler,
    /// Slips and short leg, waiting on an edge or a bat-pad.
    Close,
    /// In the ring or the deep, set to where the batter scores.
    Field,
}

/// A fielder, as a right-hander's field has them (x, z).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Fielder {
    pub name: &'static str,
    pub at: Vec2,
    /// Where they stood for the ball before: they walk across from it.
    pub from: Vec2,
    pub role: Role,
    /// How fast they are jogging to another place, and how far they have.
    pub going: Vec2,
    pub gone: f32,
}

impl Fielder {
    pub fn keeper(&self) -> bool {
        self.role == Role::Keeper
    }
}

const fn fielder(name: &'static str, x: f32, z: f32, role: Role) -> Fielder {
    Fielder {
        name,
        at: Vec2::new(x, z),
        from: Vec2::new(x, z),
        role,
        going: Vec2::ZERO,
        gone: 0.0,
    }
}

/// A field a captain may set, for a right-hander (x, z): two slips or a slip
/// and seven others, no more than two of them outside the ring.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Layout {
    slips: &'static [(f32, f32)],
    others: &'static [(f32, f32)],
    /// Past the powerplay, the last of the slips or of the others inside the
    /// ring goes out here.
    deep: (f32, f32),
}

const KEEPER_BACK: Fielder = fielder("keeper", -0.4, -13.0, Role::Keeper);
const KEEPER_UP: Fielder = fielder("keeper", -0.35, -1.1, Role::Keeper);
const BOWLER_QUICK: Fielder = fielder("bowler", -1.2, 14.5, Role::Bowler);
const BOWLER_SLOW: Fielder = fielder("bowler", -1.0, 16.5, Role::Bowler);

const PACE_LAYOUTS: [Layout; 4] = [
    // Two slips, the runs guarded either side.
    Layout {
        slips: &[(-2.5, -13.8), (-4.7, -14.0)],
        others: &[
            (-24.0, 2.0),
            (-23.0, 17.0),
            (-12.0, 39.0),
            (12.0, 39.0),
            (22.0, 15.0),
            (50.0, 2.0),
            (16.0, -45.0),
        ],
        deep: (-44.0, 36.0),
    },
    // The leg side packed.
    Layout {
        slips: &[(-2.5, -13.8)],
        others: &[
            (-24.0, -2.0),
            (-23.0, 19.0),
            (-11.0, 40.0),
            (13.0, 39.0),
            (23.0, 16.0),
            (23.0, -7.0),
            (47.0, -20.0),
            (-28.0, -42.0),
        ],
        deep: (46.0, 38.0),
    },
    // The off side packed.
    Layout {
        slips: &[(-2.5, -13.8), (-4.7, -14.0)],
        others: &[
            (-23.0, -9.0),
            (-24.5, 9.0),
            (-20.0, 26.0),
            (-9.0, 40.0),
            (16.0, 34.0),
            (50.0, -6.0),
            (-30.0, -41.0),
        ],
        deep: (-52.0, 10.0),
    },
    // For the short ball, out on the hook.
    Layout {
        slips: &[(-2.5, -13.8)],
        others: &[
            (-24.0, -3.0),
            (-23.0, 16.0),
            (-12.0, 39.0),
            (12.0, 39.0),
            (22.0, 19.0),
            (25.0, 1.0),
            (24.0, -42.0),
            (47.0, 34.0),
        ],
        deep: (-34.0, -36.0),
    },
];

const SPIN_LAYOUTS: [Layout; 3] = [
    Layout {
        slips: &[(-1.9, -2.8)],
        others: &[
            (-24.0, 2.0),
            (-23.0, 17.0),
            (-12.0, 39.0),
            (12.0, 39.0),
            (23.0, 17.0),
            (23.0, -9.0),
            (50.0, 0.0),
            (16.0, 62.0),
        ],
        deep: (-44.0, 36.0),
    },
    Layout {
        slips: &[(-1.9, -2.8)],
        others: &[
            (-24.0, -4.0),
            (-24.0, 13.0),
            (-17.0, 30.0),
            (11.0, 40.0),
            (23.0, 15.0),
            (24.0, -7.0),
            (46.0, 38.0),
            (-17.0, 61.0),
        ],
        deep: (-52.0, 8.0),
    },
    Layout {
        slips: &[(-1.9, -2.8)],
        others: &[
            (-24.0, 0.0),
            (-22.0, 20.0),
            (-10.0, 40.0),
            (14.0, 36.0),
            (24.0, 13.0),
            (24.0, -6.0),
            (50.0, -8.0),
            (-46.0, 32.0),
        ],
        deep: (16.0, 62.0),
    },
];

/// What a ball does to the batter, which a field is set for.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Does {
    /// Leaves the bat: edges, and drives on the off side.
    Away,
    /// Comes in at the pads: worked to leg.
    Into,
    /// Is hit too soon, high and straight.
    Slower,
    /// Climbs: pulled, and off the top edge.
    Bounce,
    /// Hurries on: played late and straight.
    Skid,
}

impl Does {
    pub const ALL: [Does; 5] = [
        Does::Away,
        Does::Into,
        Does::Slower,
        Does::Bounce,
        Does::Skid,
    ];

    /// What a ball held with `grip` does to a `hand`ed batter.
    pub fn of(grip: &Grip, action: Action, hand: Hand) -> Does {
        // Swing is told by the batter, turn by the bowling arm.
        let into = grip.swing + grip.turn * action.arm.side() * hand.side();
        if grip.pace < 0.9 {
            Does::Slower
        } else if grip.pace > 1.02 {
            Does::Skid
        } else if grip.kick.1 >= 1.15 {
            Does::Bounce
        } else if into < 0.0 {
            Does::Away
        } else {
            Does::Into
        }
    }

    fn layout(self, bowler: Bowler) -> &'static Layout {
        match (bowler, self) {
            (Bowler::Pace, Does::Away) => &PACE_AWAY,
            (Bowler::Pace, Does::Into) => &PACE_INTO,
            (Bowler::Pace, Does::Slower) => &PACE_SLOWER,
            (Bowler::Pace, Does::Bounce) => &PACE_BOUNCE,
            (Bowler::Pace, Does::Skid) => &PACE_LAYOUTS[0],
            (Bowler::Spin, Does::Away) => &SPIN_AWAY,
            (Bowler::Spin, Does::Into) => &SPIN_INTO,
            (Bowler::Spin, Does::Bounce) => &SPIN_BOUNCE,
            (Bowler::Spin, Does::Slower | Does::Skid) => &SPIN_STRAIGHT,
        }
    }
}

// The fields for what a ball does. They are set for where a batter hits each,
// as `examples/spell.rs fields` has it: square, and straight.

/// Two slips and the off side packed.
const PACE_AWAY: Layout = Layout {
    slips: &[(-2.5, -13.8), (-4.7, -14.0)],
    others: &[
        (-23.0, -9.0),
        (-24.5, 8.0),
        (-21.0, 24.0),
        (-10.0, 40.0),
        (14.0, 36.0),
        (50.0, -4.0),
        (-50.0, 12.0),
    ],
    deep: (-30.0, -41.0),
};

/// The leg side packed, and tight straight.
const PACE_INTO: Layout = Layout {
    slips: &[(-2.5, -13.8)],
    others: &[
        (-24.0, 2.0),
        (-20.0, 25.0),
        (-9.0, 40.0),
        (13.0, 39.0),
        (23.0, 16.0),
        (23.0, -9.0),
        (50.0, 4.0),
        (46.0, -22.0),
    ],
    deep: (-50.0, 16.0),
};

/// Men back straight, for one hit too soon.
const PACE_SLOWER: Layout = Layout {
    slips: &[(-2.5, -13.8)],
    others: &[
        (-24.0, -4.0),
        (-24.0, 12.0),
        (-19.0, 28.0),
        (-8.0, 41.0),
        (13.0, 38.0),
        (22.0, 16.0),
        (50.0, -2.0),
        (-17.0, 61.0),
    ],
    deep: (-50.0, 12.0),
};

/// Out on the hook, and behind square on both sides.
const PACE_BOUNCE: Layout = Layout {
    slips: &[(-2.5, -13.8)],
    others: &[
        (-24.0, -6.0),
        (-24.0, 11.0),
        (-18.0, 29.0),
        (-6.0, 41.0),
        (13.0, 38.0),
        (24.0, 12.0),
        (50.0, 2.0),
        (36.0, -36.0),
    ],
    deep: (-51.0, 6.0),
};

/// The off side packed, and one out for the sweep.
const SPIN_AWAY: Layout = Layout {
    slips: &[(-1.9, -2.8)],
    others: &[
        (-24.0, -5.0),
        (-24.0, 11.0),
        (-18.0, 29.0),
        (-5.0, 41.0),
        (13.0, 38.0),
        (23.0, 14.0),
        (-50.0, 10.0),
        (48.0, -14.0),
    ],
    deep: (-17.0, 61.0),
};

/// The leg side packed.
const SPIN_INTO: Layout = Layout {
    slips: &[(-1.9, -2.8)],
    others: &[
        (-24.0, 3.0),
        (-21.0, 24.0),
        (-9.0, 40.0),
        (12.0, 39.0),
        (22.0, 19.0),
        (25.0, 3.0),
        (48.0, -14.0),
        (40.0, 44.0),
    ],
    deep: (-17.0, 61.0),
};

/// Men out where one that climbs is skied.
const SPIN_BOUNCE: Layout = Layout {
    slips: &[(-1.9, -2.8)],
    others: &[
        (-24.0, -4.0),
        (-24.0, 12.0),
        (-18.0, 29.0),
        (-6.0, 41.0),
        (12.0, 39.0),
        (23.0, 18.0),
        (-50.0, 12.0),
        (16.0, 62.0),
    ],
    deep: (48.0, -12.0),
};

/// Tight and straight, and one out for the sweep.
const SPIN_STRAIGHT: Layout = Layout {
    slips: &[(-1.9, -2.8)],
    others: &[
        (-24.0, 1.0),
        (-21.0, 23.0),
        (-8.0, 38.0),
        (9.0, 39.0),
        (21.0, 22.0),
        (25.0, 4.0),
        (48.0, -14.0),
        (-48.0, 18.0),
    ],
    deep: (-15.0, 62.0),
};

/// How far round, in radians, and how much nearer or farther, as a share,
/// a fielder is set from where the layout has them, at most.
const ROUND_BY: f32 = 0.13;
const DEPTH_BY: f32 = 0.09;
/// How near the rope a fielder may be set.
const OFF_THE_ROPE: f32 = 4.0;

/// The field a captain has in mind for an over, before the batter's strokes
/// move it: a right-hander's.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Plan([Fielder; 11]);

impl Plan {
    /// The usual field for `bowler`.
    pub fn usual(bowler: Bowler, powerplay: bool) -> Plan {
        Plan::new(bowler, powerplay, 0, |_| Vec2::ZERO)
    }

    /// The field for an over, drawn by chance: the `nth` layout of those for
    /// `bowler`, with each fielder a little off their place in it.
    pub fn drawn(bowler: Bowler, powerplay: bool, nth: usize, rng: &mut Rng) -> Plan {
        Plan::new(bowler, powerplay, nth, |_| {
            Vec2::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0))
        })
    }

    /// The field for a ball that `does` this, drawn as `drawn` is.
    pub fn against(bowler: Bowler, powerplay: bool, does: Does, rng: &mut Rng) -> Plan {
        Plan::of(does.layout(bowler), bowler, powerplay, |_| {
            Vec2::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0))
        })
    }

    fn new(bowler: Bowler, powerplay: bool, nth: usize, off: impl FnMut(usize) -> Vec2) -> Plan {
        let layouts: &[Layout] = match bowler {
            Bowler::Pace => &PACE_LAYOUTS,
            Bowler::Spin => &SPIN_LAYOUTS,
        };
        Plan::of(&layouts[nth % layouts.len()], bowler, powerplay, off)
    }

    fn of(
        layout: &Layout,
        bowler: Bowler,
        powerplay: bool,
        mut off: impl FnMut(usize) -> Vec2,
    ) -> Plan {
        let (keeper, last) = match bowler {
            Bowler::Pace => (KEEPER_BACK, BOWLER_QUICK),
            Bowler::Spin => (KEEPER_UP, BOWLER_SLOW),
        };
        let mut out = [keeper; 11];
        out[10] = last;
        let slips = layout.slips.len();
        let places = layout.slips.iter().chain(layout.others);
        for (k, (f, &(x, z))) in out[1..10].iter_mut().zip(places).enumerate() {
            let role = if k < slips { Role::Close } else { Role::Field };
            let name = if k == 0 { "first slip" } else { "second slip" };
            *f = fielder(name, x, z, role);
        }
        if !powerplay {
            // The second slip, or without one the first of the others, goes
            // out.
            out[2] = fielder("", layout.deep.0, layout.deep.1, Role::Field);
        }
        for (k, f) in out.iter_mut().enumerate() {
            if f.role == Role::Field {
                let by = off(k);
                let round = f.at.x.atan2(f.at.y) + by.x * ROUND_BY;
                let depth =
                    (f.at.length() * (1.0 + by.y * DEPTH_BY)).min(rope_along(round) - OFF_THE_ROPE);
                f.at = Vec2::new(round.sin(), round.cos()) * depth;
            }
        }
        Plan(out)
    }
}

/// What fielders are called: how many degrees round from straight each goes to,
/// in the ring and in the deep.
type Names = [(f32, &'static str, &'static str)];

const OFF_SIDE: &Names = &[
    (28.0, "mid-off", "long-off"),
    (48.0, "extra cover", "deep extra cover"),
    (74.0, "cover", "deep cover"),
    (97.0, "point", "deep point"),
    (128.0, "backward point", "deep backward point"),
    (180.0, "short third", "deep third"),
];
const LEG_SIDE: &Names = &[
    (28.0, "mid-on", "long-on"),
    (72.0, "midwicket", "deep midwicket"),
    (100.0, "square leg", "deep square leg"),
    (138.0, "backward square leg", "deep backward square leg"),
    (180.0, "short fine leg", "fine leg"),
];

/// What a right-hander's fielder at `at` is called.
pub(crate) fn place_name(at: Vec2) -> &'static str {
    let round = at.x.atan2(at.y).to_degrees();
    let names = if round < 0.0 { OFF_SIDE } else { LEG_SIDE };
    let (_, near, far) = names
        .iter()
        .find(|(to, ..)| round.abs() <= *to)
        .unwrap_or(&names[names.len() - 1]);
    if outside(at) { far } else { near }
}

/// The place in the field called `name`, if there is one.
pub(crate) fn named(name: &str) -> Option<&'static str> {
    let round = OFF_SIDE.iter().chain(LEG_SIDE);
    round
        .flat_map(|&(_, near, far)| [near, far])
        .chain(["keeper", "bowler", "first slip", "second slip"])
        .find(|n| *n == name)
}

/// Whether a right-hander's fielder at `at` is outside the ring.
pub(crate) fn outside(at: Vec2) -> bool {
    !ground::in_ring(Vec3::new(at.x, 0.0, at.y))
}

/// Brings all but `most` of the fielders outside the ring just inside it,
/// those least far outside first.
fn keep_in(field: &mut [Fielder; 11], most: usize) {
    let nearest = |at: Vec2| Vec2::new(0.0, at.y.clamp(0.0, PITCH));
    let mut out: Vec<usize> = (0..field.len())
        .filter(|&k| field[k].role == Role::Field && outside(field[k].at))
        .collect();
    out.sort_by(|&a, &b| {
        let far = |k: usize| field[k].at.distance(nearest(field[k].at));
        far(b).total_cmp(&far(a))
    });
    for &k in out.iter().skip(most) {
        let from = nearest(field[k].at);
        field[k].at = from + (field[k].at - from).normalize_or_zero() * (ground::RING - 0.5);
    }
}

/// How near one another two in the ring are set, in metres, at least.
const APART: f32 = 15.0;
/// How far round from one another, in radians as the striker sees them, any two
/// are set at least, so that nobody stands behind another, and two in the deep,
/// who have the whole of the rope to guard.
const ROUND_APART: f32 = 0.45;
const DEEP_APART: f32 = 0.8;

/// How far the ring is from the striker, `angle` from straight.
pub(crate) fn ring_along(angle: f32) -> f32 {
    let (across, down) = (angle.sin().abs(), angle.cos());
    // Round the striker behind, straight along the sides, round the far end.
    if down <= 0.0 {
        ground::RING
    } else if ground::RING * down <= PITCH * across {
        ground::RING / across
    } else {
        PITCH * down + (ground::RING.powi(2) - (PITCH * across).powi(2)).sqrt()
    }
}

/// How near the line of the ring a fielder comes, either side of it, in metres.
const BY_THE_RING: f32 = 0.01;

/// How far out `at` is: up to 1 at the ring, and on to 2 as near the rope as a
/// fielder is set.
fn reach(at: Vec2) -> f32 {
    let (angle, depth) = (round(at), at.length());
    let ring = ring_along(angle);
    if outside(at) {
        let rope = rope_along(angle) - OFF_THE_ROPE;
        1.0 + ((depth - ring - BY_THE_RING) / (rope - ring)).max(1e-4)
    } else {
        (depth / (ring - BY_THE_RING)).min(1.0)
    }
}

/// The place `angle` from straight that is `reach` out.
fn placed(angle: f32, reach: f32) -> Vec2 {
    let ring = ring_along(angle);
    let depth = if reach <= 1.0 {
        reach * (ring - BY_THE_RING)
    } else {
        let rope = rope_along(angle) - OFF_THE_ROPE;
        ring + BY_THE_RING + (rope - ring) * (reach - 1.0)
    };
    along(angle, depth)
}

/// The place `share` of the way from `a` to `b`, going round the striker. It is
/// outside the ring only if one of them is.
pub(crate) fn part(a: Vec2, b: Vec2, share: f32) -> Vec2 {
    if share >= 1.0 || a == b {
        return b;
    }
    let angle = round(a) + wrap(round(b) - round(a)) * share;
    placed(angle, reach(a).lerp(reach(b), share))
}

/// Moves any of the fielders who would stand together, or one behind another,
/// apart round the striker, in the same order as in `plan`. None of them goes
/// into or out of the ring.
fn spread(field: &mut [Fielder; 11], plan: &Plan) {
    let first = plan.0.map(|f| round(f.at));
    let mut sets: Vec<usize> = (0..field.len())
        .filter(|&k| field[k].role == Role::Field)
        .collect();
    sets.sort_by(|&a, &b| first[a].total_cmp(&first[b]));
    let mut angles = first;
    for &k in &sets {
        angles[k] += wrap(round(field[k].at) - first[k]);
    }
    let was = angles;
    for _ in 0..40 {
        for (n, &a) in sets.iter().enumerate() {
            for &b in &sets[n + 1..] {
                let least = match (outside(field[a].at), outside(field[b].at)) {
                    (true, true) => DEEP_APART,
                    (false, false) => {
                        let depth = 0.5 * (ring_along(angles[a]) + ring_along(angles[b]));
                        ROUND_APART.max(APART / depth)
                    }
                    _ => ROUND_APART,
                };
                // From the one to the other, and on round to the one again.
                let gap = angles[b] - angles[a];
                let by = (least - gap).max(0.0) - (least + gap - TAU).max(0.0);
                angles[a] -= by / 2.0;
                angles[b] += by / 2.0;
            }
        }
    }
    for &k in &sets {
        if angles[k] != was[k] {
            field[k].at = placed(wrap(angles[k]), reach(field[k].at));
        }
    }
}

/// Where one stroke went, as a right-hander's field sees it: its angle
/// from straight down the ground (+ toward leg), and the runs it made.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Scored {
    pub angle: f32,
    pub runs: u8,
}

impl Scored {
    /// The stroke that sent the ball off at `vel`, for a `hand`ed batter.
    pub fn new(vel: Vec3, hand: Hand, runs: u8) -> Scored {
        Scored {
            angle: (vel.x * hand.side()).atan2(vel.z),
            runs,
        }
    }
}

/// How far a fielder is drawn toward strokes this many radians from them:
/// a stroke there counts fully, one `PULL_WIDTH` off about a third.
const PULL_WIDTH: f32 = 0.55;
/// The weight of where they were set to begin with, against the strokes.
const PRIOR: f32 = 0.8;
/// The most a fielder is moved round, in radians, from where they began.
const MOST_ROUND: f32 = 0.75;
/// Boundaries near a fielder in the ring send them back: this many
/// strokes' worth puts them halfway to the rope.
const BACK_HALF: f32 = 4.0;
/// How much each stroke before the last still counts.
const MEMORY: f32 = 0.88;
/// Metres a fielder moves between two balls of an over, at most.
const STEP: f32 = 9.0;
/// The most fielders outside the ring, in the powerplay and after it.
const OUT_AT_FIRST: usize = 2;
const OUT_LATER: usize = 5;

/// The most fielders who may be outside the ring.
pub fn most_out(powerplay: bool) -> usize {
    if powerplay { OUT_AT_FIRST } else { OUT_LATER }
}

/// The usual field for `bowler` to a `hand`ed batter in the powerplay, in
/// the world.
pub fn placings(bowler: Bowler, hand: Hand) -> [Fielder; 11] {
    set(&Plan::usual(bowler, true), hand, true, &[], None)
}

/// The field `plan` becomes for a `hand`ed batter who has scored `wagon`,
/// oldest first, in the world. The ring and the deep move round toward where
/// the runs went, and back when they went for four, but never more of them
/// outside the ring than the `powerplay`, the first overs, or the overs after
/// it allow; from `was`, the field for the ball before in the same over, a
/// step at a time.
pub fn set(
    plan: &Plan,
    hand: Hand,
    powerplay: bool,
    wagon: &[Scored],
    was: Option<&[Fielder; 11]>,
) -> [Fielder; 11] {
    let mirror = |p: Vec2| Vec2::new(p.x * hand.side(), p.y);
    let most = most_out(powerplay);
    let weights: Vec<(f32, f32, bool)> = wagon
        .iter()
        .rev()
        .enumerate()
        .map(|(age, s)| {
            let w = (0.4 + f32::from(s.runs)) * MEMORY.powi(age as i32);
            (s.angle, w, s.runs >= 4)
        })
        .collect();
    let mut out = plan.0;
    for f in out.iter_mut().filter(|f| f.role == Role::Field) {
        let round = f.at.x.atan2(f.at.y);
        let (mut pull, mut heat, mut fours) = (0.0, 0.0, 0.0);
        for &(angle, w, four) in &weights {
            let d = wrap(angle - round);
            let near = w * (-(d / PULL_WIDTH).powi(2)).exp();
            pull += near * d;
            heat += near;
            if four {
                fours += near;
            }
        }
        let turn = (pull / (PRIOR + heat)).clamp(-MOST_ROUND, MOST_ROUND);
        let angle = round + turn;
        let out_to = rope_along(angle) - 6.0;
        let at = placed(angle, reach(f.at));
        let depth = at.length();
        let depth = depth + (out_to - depth).max(0.0) * fours / (fours + BACK_HALF);
        f.at = Vec2::new(angle.sin(), angle.cos()) * depth;
    }
    keep_in(&mut out, most);
    spread(&mut out, plan);
    if let Some(was) = was {
        // All by the same share of their way, which keeps them apart.
        let most_far = (out.iter().zip(was))
            .map(|(f, w)| f.at.distance(mirror(w.at)))
            .fold(STEP, f32::max);
        let share = STEP / most_far;
        for (f, w) in out.iter_mut().zip(was) {
            f.from = mirror(w.at);
            if f.role == Role::Field {
                f.at = part(f.from, f.at, share);
            }
        }
        keep_in(&mut out, most);
    }
    for f in &mut out {
        if f.role == Role::Field {
            f.name = place_name(f.at);
        }
        f.at = mirror(f.at);
        f.from = if was.is_some() { mirror(f.from) } else { f.at };
    }
    out
}

/// How far round from straight down the ground `at` is, as the striker sees it.
pub(crate) fn round(at: Vec2) -> f32 {
    at.x.atan2(at.y)
}

/// The place `depth` from the striker, `angle` from straight.
pub(crate) fn along(angle: f32, depth: f32) -> Vec2 {
    Vec2::new(angle.sin(), angle.cos()) * depth
}

/// `a` turned into -π..π.
pub(crate) fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// How far the rope is from the striker, `angle` from straight.
fn rope_along(angle: f32) -> f32 {
    let u = Vec2::new(angle.sin(), angle.cos());
    let along = u.dot(ground::CENTRE);
    along + (along * along - ground::CENTRE.length_squared() + ROPE * ROPE).sqrt()
}

/// How good the fielding side is, as a share of the best: how fast they
/// get to the ball, and how often they hold a catch.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Skill {
    pub pace: f32,
    pub hands: f32,
}

impl Skill {
    pub const BEST: Skill = Skill {
        pace: 1.0,
        hands: 1.0,
    };
}

/// How fast a fielder gets going from set, metres a second each second.
const ACCEL: f32 = 5.0;

/// Seconds to run `far` metres from set, up to `top` metres a second.
fn run_time(far: f32, top: f32) -> f32 {
    let speeding = top * top / (2.0 * ACCEL);
    if far < speeding {
        (2.0 * far / ACCEL).sqrt()
    } else {
        top / ACCEL + (far - speeding) / top
    }
}

/// How a fielder moves.
fn moves(f: &Fielder) -> (f32, f32, f32) {
    // Reaction, metres per second, and how far a dive or a stretch reaches.
    match f.role {
        Role::Keeper => (0.12, 4.0, 0.9),
        // Still in the follow-through.
        Role::Bowler => (0.45, 6.0, 1.2),
        _ => (0.3, 8.0, 1.5),
    }
}

/// Catches below this, about the shins, are out of reach: the ball is
/// on its way into the turf.
const LOWEST: f32 = 0.3;

/// Catches above this are out of reach.
fn highest(f: &Fielder) -> f32 {
    if f.keeper() { 2.2 } else { 2.7 }
}

/// A fielder running to where they meet the ball.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Chase {
    pub by: usize,
    pub from: Vec3,
    pub to: Vec3,
    pub start: f32,
    pub arrive: f32,
}

/// What became of a ball off the bat.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Fate {
    Caught {
        by: usize,
        at: f32,
    },
    Boundary {
        six: bool,
        at: f32,
    },
    /// Stopped at `at` by a fielder who went `moved` metres for it.
    Fielded {
        by: usize,
        at: f32,
        moved: f32,
    },
}

/// The fate of the ball flying `flight` off the bat at `hit`, and who
/// went after it. `dropped` hears of each chance put down.
pub fn field(
    flight: &Flight,
    hit: f32,
    fielders: &[Fielder],
    skill: Skill,
    rng: &mut Rng,
    mut dropped: impl FnMut(usize),
) -> (Fate, Option<Chase>) {
    let mut tried = vec![false; fielders.len()];
    let need = |f: &Fielder, p: Vec3, reach: f32| {
        let (react, speed, _) = moves(f);
        let far = (Vec2::new(p.x, p.z).distance(f.at) - reach).max(0.0);
        react + run_time(far, speed * skill.pace)
    };
    let chase = |by: usize, to: Vec3, arrive: f32| {
        let f = &fielders[by];
        Some(Chase {
            by,
            from: Vec3::new(f.at.x, 0.0, f.at.y),
            to: Vec3::new(to.x, 0.0, to.z),
            start: hit + moves(f).0,
            arrive,
        })
    };
    // Whoever comes nearest to cutting it off, and where, should it beat
    // them all: they run for it anyway.
    let mut nearest: Option<(f32, usize, Vec3)> = None;
    let first = ((hit - flight.start) / crate::ball::DT).ceil() as usize;
    for i in first..flight.samples.len() {
        let t = flight.time(i);
        let p = flight.samples[i];
        let since = t - hit;
        let landed = flight.first_bounce(hit).is_some_and(|(b, _)| b <= t);
        if ground::from_centre(p) > ROPE {
            return (
                Fate::Boundary {
                    six: !landed,
                    at: t,
                },
                nearest.and_then(|(_, k, p)| chase(k, p, hit + need(&fielders[k], p, 0.8))),
            );
        }
        for (k, f) in fielders.iter().enumerate() {
            let late = need(f, p, 0.8) - since;
            if nearest.is_none_or(|(l, ..)| late < l) {
                nearest = Some((late, k, p));
            }
        }
        if !landed {
            for (k, f) in fielders.iter().enumerate() {
                let (_, _, reach) = moves(f);
                if tried[k] || p.y > highest(f) || p.y < LOWEST || need(f, p, reach) > since {
                    continue;
                }
                tried[k] = true;
                let d = Vec2::new(p.x, p.z).distance(f.at);
                let speed = flight.vel(t).length();
                let sure = if d < 0.7 { 0.96 } else { 0.78 } - if speed > 30.0 { 0.2 } else { 0.0 };
                // Off balance in the follow-through, the bowler seldom holds one.
                let sure = if f.role == Role::Bowler {
                    sure * 0.4
                } else {
                    sure
                };
                if rng.chance(sure * skill.hands) {
                    return (Fate::Caught { by: k, at: t }, chase(k, p, t));
                }
                dropped(k);
            }
        } else if p.y < 1.0 {
            let stop = fielders
                .iter()
                .enumerate()
                .filter(|(_, f)| need(f, p, 0.8) <= since)
                .min_by(|a, b| need(a.1, p, 0.8).total_cmp(&need(b.1, p, 0.8)));
            if let Some((k, _)) = stop {
                let moved = Vec2::new(p.x, p.z).distance(fielders[k].at);
                return (
                    Fate::Fielded {
                        by: k,
                        at: t,
                        moved,
                    },
                    chase(k, p, t),
                );
            }
        }
    }
    // It stopped where no one had yet reached: the nearest gets to it.
    let p = *flight
        .samples
        .last()
        .expect("a flight has its first sample");
    let end = flight.end();
    let (k, t) = fielders
        .iter()
        .enumerate()
        .map(|(k, f)| (k, (hit + need(f, p, 0.8)).max(end)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("there are fielders");
    let moved = Vec2::new(p.x, p.z).distance(fielders[k].at);
    (
        Fate::Fielded {
            by: k,
            at: t,
            moved,
        },
        chase(k, p, t),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ball::Ball;
    use crate::running;

    fn off_the_bat(vel: Vec3) -> Flight {
        let ball = Ball {
            bounces: 1,
            ..Ball::new(Vec3::new(0.0, 0.8, 1.9), vel)
        };
        Flight::fly(ball, 1.0, 15.0, |_, b| {
            ground::from_centre(b.pos) > ROPE + 2.0
        })
    }

    #[test]
    fn over_the_rope_on_the_full_is_six_and_along_the_ground_four() {
        let mut rng = Rng::new(1);
        let high = off_the_bat(Vec3::new(0.0, 22.0, 30.0));
        assert!(matches!(
            field(&high, 1.0, &[], Skill::BEST, &mut rng, |_| {}).0,
            Fate::Boundary { six: true, .. }
        ));
        let low = off_the_bat(Vec3::new(0.0, 1.0, 34.0));
        assert!(matches!(
            field(&low, 1.0, &[], Skill::BEST, &mut rng, |_| {}).0,
            Fate::Boundary { six: false, .. }
        ));
    }

    #[test]
    fn someone_runs_after_a_boundary_they_cannot_stop() {
        let field_ = placings(Bowler::Pace, Hand::Right);
        for vel in [
            Vec3::new(0.0, 1.0, 34.0),
            Vec3::new(-24.0, 1.0, 24.0),
            Vec3::new(10.0, 22.0, 28.0),
        ] {
            let flight = off_the_bat(vel);
            let (fate, chase) = field(&flight, 1.0, &field_, Skill::BEST, &mut Rng::new(1), |_| {});
            assert!(matches!(fate, Fate::Boundary { .. }), "{vel}: {fate:?}");
            let c = chase.expect("someone chases a boundary");
            // Toward the ball's line, nearer it than where they stood.
            let way = Vec2::new(vel.x, vel.z).normalize();
            let line = |p: Vec3| {
                let p = Vec2::new(p.x, p.z);
                (p - way * p.dot(way)).length()
            };
            assert!(
                line(c.to) < line(c.from),
                "{vel}: {} ran {} to {}",
                field_[c.by].name,
                c.from,
                c.to
            );
            assert!(c.arrive > c.start, "{c:?}");
        }
    }

    #[test]
    fn an_edge_to_the_keeper_is_usually_caught() {
        let field_ = placings(Bowler::Pace, Hand::Right);
        let caught = (0..40)
            .filter(|&seed| {
                let edge = off_the_bat(Vec3::new(-0.3, 3.0, -24.0));
                matches!(
                    field(
                        &edge,
                        1.0,
                        &field_,
                        Skill::BEST,
                        &mut Rng::new(seed),
                        |_| {}
                    )
                    .0,
                    Fate::Caught { by: 0 | 1, .. }
                )
            })
            .count();
        assert!(caught > 28, "{caught} of 40");
    }

    #[test]
    fn a_push_into_the_ring_is_a_single_at_most_and_the_deep_gives_more() {
        let field_ = placings(Bowler::Pace, Hand::Right);
        let runs = |vel: Vec3| {
            let flight = off_the_bat(vel);
            let rng = &mut Rng::new(1);
            match field(&flight, 1.0, &field_, Skill::BEST, rng, |_| {}).0 {
                Fate::Fielded { at, moved, .. } => {
                    let p = flight.at(at);
                    let throw = running::throw_in(p, at, moved, None, (1.0, 1.0), rng);
                    running::careful(&throw, 1.0, 0.4, 0.0).len()
                }
                other => panic!("{other:?}"),
            }
        };
        assert!(runs(Vec3::new(-2.0, -0.5, 3.0)) <= 1);
        // Straight at mid-off, hard: a quick single at most.
        assert!(runs(Vec3::new(-7.3, 0.0, 25.0)) <= 1);
        // Into the gap between midwicket and mid-on: they run.
        assert!(runs(Vec3::new(13.0, 0.0, 20.0)) >= 1);
    }

    /// The angle from straight down the ground of a right-hander's fielder.
    fn round(f: &Fielder) -> f32 {
        f.at.x.atan2(f.at.y)
    }

    /// How far the fielder nearest `angle` is from it, in radians.
    fn off(field: &[Fielder; 11], angle: f32) -> f32 {
        field
            .iter()
            .filter(|f| f.role == Role::Field)
            .map(|f| wrap(round(f) - angle).abs())
            .fold(f32::INFINITY, f32::min)
    }

    /// Every layout, before and after the powerplay, some way off its place.
    fn plans() -> impl Iterator<Item = (Plan, bool)> {
        (0..80).map(|n| {
            let mut rng = Rng::new(n as u64);
            let kind = [Bowler::Pace, Bowler::Spin][n % 2];
            let powerplay = n % 4 < 2 && kind == Bowler::Pace;
            (Plan::drawn(kind, powerplay, n / 4, &mut rng), powerplay)
        })
    }

    #[test]
    fn the_field_moves_round_to_where_the_runs_go_a_step_at_a_time() {
        for (plan, powerplay) in plans() {
            // Between two of them, as near as they stand in the ring.
            let between = APART / 2.0 / 25.0;
            for angle in [-1.2, -0.6, 0.3, 0.75, 1.3] {
                let wagon = [Scored { angle, runs: 2 }; 4];
                let base = set(&plan, Hand::Right, powerplay, &[], None);
                let moved = set(&plan, Hand::Right, powerplay, &wagon, None);
                assert!(
                    off(&moved, angle) < off(&base, angle).max(between),
                    "{angle}: {} from {}",
                    off(&moved, angle),
                    off(&base, angle)
                );
                assert_eq!(moved[1].at, base[1].at, "the slips stay");
                // From the last ball's field, no one moves more than a step.
                let next = set(&plan, Hand::Right, powerplay, &wagon, Some(&base));
                for (f, was) in next.iter().zip(&base) {
                    assert_eq!(f.from, was.at);
                    assert!(f.at.distance(was.at) <= STEP + 4.0, "{}", f.name);
                }
                // A left-hander's field is the mirror.
                let left = set(&plan, Hand::Left, powerplay, &wagon, None);
                for (l, r) in left.iter().zip(&moved) {
                    assert!((l.at.x + r.at.x).abs() < 1e-4 && l.name == r.name);
                }
            }
        }
    }

    #[test]
    fn a_field_obeys_the_ring_and_no_two_stand_together() {
        let mut rng = Rng::new(9);
        for (plan, powerplay) in plans() {
            let wagon: Vec<Scored> = (0..12)
                .map(|_| Scored {
                    angle: rng.range(-1.6, 1.6),
                    runs: [0, 1, 4, 4][(rng.unit() * 4.0) as usize % 4],
                })
                .collect();
            let mut was = None;
            for n in 0..=wagon.len() {
                let now = set(&plan, Hand::Right, powerplay, &wagon[..n], was.as_ref());
                let deep = now
                    .iter()
                    .filter(|f| f.role == Role::Field && outside(f.at))
                    .count();
                assert!(deep <= if powerplay { 2 } else { 5 }, "{deep} out");
                for (k, a) in now.iter().enumerate() {
                    assert!(ground::CENTRE.distance(a.at) < ROPE - 1.0, "{a:?}");
                    for b in &now[k + 1..] {
                        let apart = a.at.distance(b.at);
                        let least = match (a.role, b.role) {
                            (Role::Field, Role::Field) => 11.0,
                            _ => 1.5,
                        };
                        assert!(apart > least, "{} and {}: {apart}", a.name, b.name);
                    }
                }
                // Nobody is behind another, nor two together on the rope once
                // they have got to where they are going.
                let there = set(&plan, Hand::Right, powerplay, &wagon[..n], None);
                for (field, least) in [(now, [0.35; 2]), (there, [ROUND_APART, DEEP_APART])] {
                    let sets = field.iter().filter(|f| f.role == Role::Field);
                    let sets: Vec<&Fielder> = sets.collect();
                    for (k, a) in sets.iter().enumerate() {
                        for b in &sets[k + 1..] {
                            let apart = wrap(round(a) - round(b)).abs();
                            let least = least[usize::from(outside(a.at) && outside(b.at))];
                            assert!(apart > least - 0.02, "{} and {}: {apart}", a.name, b.name);
                        }
                    }
                }
                was = Some(now);
            }
        }
    }

    #[test]
    fn the_usual_places_have_their_names() {
        let names: Vec<&str> = placings(Bowler::Pace, Hand::Left)
            .iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(
            names,
            [
                "keeper",
                "first slip",
                "second slip",
                "point",
                "cover",
                "mid-off",
                "mid-on",
                "midwicket",
                "deep square leg",
                "fine leg",
                "bowler"
            ]
        );
    }

    #[test]
    fn fours_send_the_ring_back() {
        let plan = Plan::usual(Bowler::Pace, false);
        let base = set(&plan, Hand::Right, false, &[], None);
        let fours = [Scored {
            angle: 0.3,
            runs: 4,
        }; 6];
        let moved = set(&plan, Hand::Right, false, &fours, None);
        let deepest = |field: &[Fielder; 11]| {
            field
                .iter()
                .filter(|f| f.role == Role::Field && wrap(round(f) - 0.3).abs() < 0.5)
                .map(|f| f.at.length())
                .fold(0.0, f32::max)
        };
        assert!(deepest(&moved) > deepest(&base) + 12.0);
    }
}
