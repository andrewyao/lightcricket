//! The game's picture and sound, apart from the browser: everything here
//! builds and tests natively. `main.rs` is the web shell around it.

pub mod board;
pub mod camera;
pub mod cards;
pub mod crowd;
pub mod cup;
pub mod eye;
pub mod fixture;
pub mod frame;
pub mod kept;
pub mod kit;
pub mod map;
mod motion;
pub mod nation;
#[cfg(target_arch = "wasm32")]
pub mod native;
pub mod people;
pub mod phone;
pub mod pull;
pub mod push;
pub mod record;
pub mod saved;
pub mod session;
pub mod spell;
pub mod stadium;
pub mod swing;
pub mod usage;
