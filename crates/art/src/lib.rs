//! The cricketers and the ground's own surfaces, installed into
//! lightrender before anything draws. Native builds embed the people; the
//! web client fetches them apart from the wasm.

use lightrender::assets::{self, Assets, Installed};
use lightrender::figure::{BadAsset, Character};
use lightrender::{ModelId, ModelInfo};

pub mod letters;

/// The body in pads and a helmet, second in the figures file. Its helmet
/// takes `Paint::hair`, and it has no hands: `GLOVES` close round the bat.
pub const BATTER: Character = Character::Woman;

/// The left glove, then the right, each gripping a handle through its
/// origin: +Y toward the blade, +Z toward the wrist.
pub const GLOVES: [ModelId; 2] = [ModelId(0), ModelId(1)];

/// Small enough to ship in the wasm.
const GLOVE_MODELS: &[u8] = include_bytes!("gloves.bin");
const GLOVE_INFO: [ModelInfo; 2] = [ModelInfo::plain("glove-l"), ModelInfo::plain("glove-r")];

/// Where the web client fetches the people, relative to the page.
pub const URL: &str = env!("CRICKET_URL_FIGURES");

/// An animals file with none: the game draws no animals.
const NO_BEASTS: &[u8] = b"LSBS\0";

/// Ground and equipment surfaces, by `Instance::with_surface` slot.
pub mod surface {
    /// The pitch strip: creases, wear, and grain. Its instance is centred
    /// halfway down the pitch.
    pub const PITCH: u8 = 0;
    /// The outfield: mown stripes and the lighter square.
    pub const OUTFIELD: u8 = 1;
    /// The boundary boards: lit advertising panels.
    pub const BOARDS: u8 = 2;
    /// The stands: rows of seated spectators.
    pub const CROWD: u8 = 3;
    pub const WILLOW: u8 = 4;
    pub const DECAL: u8 = 5;
    pub const GLOVE: u8 = 7;
    pub const BALL: u8 = 8;
    pub const GLASS: u8 = 9;
    /// The sight screens: slatted, with plain paper for words along the top.
    pub const SCREEN: u8 = 10;
    /// One letter on a sight screen, `letters::colour` saying which.
    pub const LETTER: u8 = 11;
}

/// WGSL for `surface`'s slots.
pub const SURFACES: &str = include_str!("surfaces.wgsl");

/// Starts the web client's downloads, as the page opens.
#[cfg(target_arch = "wasm32")]
pub fn fetch() {
    lightrender::web::start(&[URL]);
}

/// The fetched assets, installed: what a web `Gpu` waits on.
#[cfg(target_arch = "wasm32")]
pub async fn ready() -> Result<Installed, lightrender::web::LoadError> {
    lightrender::web::ready([URL], |[figures]| install(figures)).await
}

/// Parses the assets into lightrender, once.
pub fn install(figures: &[u8]) -> Result<Installed, BadAsset> {
    assets::install(Assets {
        figures,
        beasts: NO_BEASTS,
        models: &[GLOVE_MODELS],
        info: &GLOVE_INFO,
        surfaces: Some(SURFACES),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub const EMBEDDED: &[u8] = include_bytes!("../assets/figures.bin");

/// The embedded assets, installed on the first call.
#[cfg(not(target_arch = "wasm32"))]
pub fn installed() -> Installed {
    install(EMBEDDED).expect("the embedded assets parse: `the_embedded_assets_install` checks them")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_assets_install() {
        install(EMBEDDED).unwrap();
    }
}
