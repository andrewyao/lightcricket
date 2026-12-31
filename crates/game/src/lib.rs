//! The game's rules and physics: deterministic, with no I/O or clock.
//! Seeded chance comes from `lightmath::Rng`.

pub mod ball;
pub mod batter;
pub mod book;
pub mod bot;
pub mod delivery;
pub mod difficulty;
pub mod fielding;
pub mod ground;
pub mod innings;
pub mod play;
pub mod rand;
pub mod running;
pub mod scorecard;
pub mod shift;
pub mod shot;
pub mod stance;
pub mod umpire;
