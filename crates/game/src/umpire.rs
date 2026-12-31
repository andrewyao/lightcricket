//! The decisions: bowled, and leg before wicket. Run outs are `running`'s.

use glam::Vec3;

use crate::ball::{Flight, RADIUS};
use crate::ground::{STUMP_HEIGHT, WICKET_HALF};
use crate::stance::{Hand, Stance};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Dismissal {
    Bowled,
    Lbw,
    /// By the fielder at this index of `fielding::placings`.
    Caught {
        by: usize,
    },
    /// Going for one more than the `runs` they had made.
    RunOut {
        runs: u8,
    },
}

impl Dismissal {
    pub fn name(self) -> &'static str {
        match self {
            Dismissal::Bowled => "Bowled",
            Dismissal::Lbw => "LBW",
            Dismissal::Caught { .. } => "Caught",
            Dismissal::RunOut { .. } => "Run out",
        }
    }
}

/// When the ball, after `after`, breaks the striker's wicket, if it does.
pub fn hits_stumps(flight: &Flight, after: f32) -> Option<f32> {
    let t = flight.crossing(0.0, after)?;
    let p = flight.at(t);
    (p.x.abs() <= WICKET_HALF + RADIUS && p.y <= STUMP_HEIGHT + RADIUS * 0.5).then_some(t)
}

/// The striker's pads and legs, a right-hander's, about an unmoved stance:
/// x, y, then z, each low to high.
const PADS: [(f32, f32); 3] = [(0.0, 0.42), (0.0, 0.9), (0.55, 1.75)];

/// Whether the right-hander's point `p` is on the pads.
fn on_pads(p: Vec3) -> bool {
    let [(x0, x1), (y0, y1), (z0, z1)] = PADS;
    (x0 - RADIUS..=x1 + RADIUS).contains(&p.x)
        && (y0..=y1 + RADIUS).contains(&p.y)
        && (z0..=z1).contains(&p.z)
}

/// When the ball first strikes the batter's pads, between `after` and
/// `before`.
pub fn hits_pads(flight: &Flight, stance: &Stance, after: f32, before: f32) -> Option<f32> {
    (0..flight.samples.len())
        .map(|i| (flight.time(i), flight.samples[i]))
        .skip_while(|&(t, _)| t < after)
        .take_while(|&(t, _)| t <= before)
        .find(|&(_, p)| on_pads(stance.local(p)))
        .map(|(t, _)| t)
}

/// Whether a ball that struck the pads at `struck`, flying as `flight`
/// would have without them, is out leg before wicket. `offered` says the
/// batter tried to play it.
pub fn lbw(flight: &Flight, hand: Hand, struck: f32, offered: bool) -> bool {
    let leg = |p: Vec3| p.x * hand.side();
    let line = WICKET_HALF + RADIUS;
    if let Some((_, pitched)) = flight.first_bounce(0.0).filter(|&(t, _)| t < struck)
        && leg(pitched) > line
    {
        return false;
    }
    let impact = leg(flight.at(struck));
    if impact > line || (impact < -line && offered) {
        return false;
    }
    hits_stumps(flight, struck).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::tests::ball_at;

    #[test]
    fn a_straight_ball_left_alone_breaks_the_wicket() {
        let d = ball_at(-0.09, 3.0, 130.0);
        assert!(hits_stumps(&d.flight, 0.0).is_some());
        assert_eq!(
            hits_pads(&d.flight, &Stance::new(Hand::Right), 0.0, 9.0),
            None,
            "off stump passes the pads"
        );
        let wide = ball_at(-0.6, 3.0, 130.0);
        assert_eq!(hits_stumps(&wide.flight, 0.0), None);
    }

    #[test]
    fn pitched_outside_leg_is_not_out_but_in_line_and_hitting_is() {
        let stance = Stance::new(Hand::Right);
        // In line, middle and leg: it hits the pads, then would hit the stumps.
        let d = ball_at(0.06, 4.0, 125.0);
        let t = hits_pads(&d.flight, &stance, 0.0, 9.0).expect("it hits the pads");
        assert!(lbw(&d.flight, Hand::Right, t, true));
        // Pitched outside leg, swinging back: never out.
        let mut leg = ball_at(0.3, 2.0, 125.0);
        leg.flight = Flight::fly(
            crate::ball::Ball {
                drift: 0.0,
                turn: -1.0,
                ..leg.ball
            },
            0.0,
            3.0,
            |_, b| b.pos.z < -2.0,
        );
        if let Some(t) = hits_pads(&leg.flight, &stance, 0.0, 9.0) {
            assert!(!lbw(&leg.flight, Hand::Right, t, true));
        }
    }
}
