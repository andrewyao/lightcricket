//! Capitals and figures for `surface::LETTER`, each drawn with strokes from
//! one set. An instance's colour says which strokes, and how dark.

/// The strokes, in the order `CUSTOM_STROKES` in `surfaces.wgsl` places them.
/// A letter's box has cut corners and a crossbar.
#[derive(Copy, Clone)]
enum S {
    Top,
    TopLeft,
    TopRight,
    CutTopLeft,
    CutTopRight,
    LeftHigh,
    RightHigh,
    LeftTip,
    RightTip,
    Bar,
    BarLeft,
    BarRight,
    LeftMid,
    RightMid,
    CutLeftAbove,
    CutRightAbove,
    CutLeftBelow,
    CutRightBelow,
    Foot,
    FootLeft,
    FootRight,
    CutFootLeft,
    CutFootRight,
    LeftLow,
    RightLow,
    LeftToe,
    RightToe,
    FromTopLeft,
    FromTopRight,
    ToFootLeft,
    ToFootRight,
    StemHigh,
    StemLow,
    SlantLeft,
    SlantRight,
    Stop,
    Flag,
    Spur,
    LegLeft,
    LegRight,
    LowBar,
    Four,
}
use S::*;

/// The upright on each side, whole.
const LEFT: [S; 5] = [LeftTip, LeftHigh, LeftMid, LeftLow, LeftToe];
const RIGHT: [S; 5] = [RightTip, RightHigh, RightMid, RightLow, RightToe];
const ROOF: [S; 3] = [CutTopLeft, Top, CutTopRight];
const FLOOR: [S; 3] = [CutFootLeft, Foot, CutFootRight];
const LID: [S; 3] = [TopLeft, Top, TopRight];
const BASE: [S; 3] = [FootLeft, Foot, FootRight];
const CROSS: [S; 3] = [BarLeft, Bar, BarRight];
/// A rounded bowl on the right of a `LEFT`, above and below the bar.
const BOWL: [S; 6] = [TopLeft, Top, CutTopRight, RightHigh, CutRightAbove, Bar];
const BELLY: [S; 5] = [CutRightBelow, RightLow, CutFootRight, Foot, FootLeft];
const SIDES: [S; 6] = [LeftHigh, LeftMid, LeftLow, RightHigh, RightMid, RightLow];

/// The strokes of `c`, or `None` if it has no letter here.
fn strokes(c: char) -> Option<Vec<S>> {
    let parts: &[&[S]] = match c {
        'A' => &[&[LegLeft, LegRight, LowBar]],
        'B' => &[&LEFT, &BOWL, &BELLY, &[BarLeft]],
        'C' => &[&ROOF, &FLOOR, &[LeftHigh, LeftMid, LeftLow]],
        'D' => &[
            &LEFT,
            &[TopLeft, Top, CutTopRight, RightHigh, RightMid],
            &[RightLow, CutFootRight, Foot, FootLeft],
        ],
        'E' => &[&LEFT, &LID, &BASE, &[BarLeft, Bar]],
        'F' => &[&LEFT, &LID, &[BarLeft, Bar]],
        'G' => &[
            &ROOF,
            &FLOOR,
            &[LeftHigh, LeftMid, LeftLow, BarRight, Spur, RightLow],
        ],
        'H' => &[&LEFT, &RIGHT, &CROSS],
        'I' => &[&[StemHigh, StemLow]],
        'J' => &[&FLOOR, &[RightTip, RightHigh, RightMid, RightLow]],
        'K' => &[&LEFT, &[BarLeft, Bar, FromTopRight, ToFootRight]],
        'L' => &[&LEFT, &BASE],
        'M' => &[&LEFT, &RIGHT, &[FromTopLeft, FromTopRight]],
        'N' => &[&LEFT, &RIGHT, &[FromTopLeft, ToFootRight]],
        'O' | '0' => &[&ROOF, &FLOOR, &SIDES],
        'P' => &[&LEFT, &BOWL, &[BarLeft]],
        'Q' => &[&ROOF, &FLOOR, &SIDES, &[ToFootRight]],
        'R' => &[&LEFT, &BOWL, &[BarLeft, ToFootRight]],
        'S' => &[
            &ROOF,
            &FLOOR,
            &[LeftHigh, CutLeftAbove, Bar, CutRightBelow, RightLow],
        ],
        'T' => &[&LID, &[StemHigh, StemLow]],
        'U' => &[&FLOOR, &SIDES, &[LeftTip, RightTip]],
        'V' => &[&[SlantLeft, SlantRight]],
        'W' => &[&LEFT, &RIGHT, &[ToFootLeft, ToFootRight]],
        'X' => &[&[FromTopLeft, FromTopRight, ToFootLeft, ToFootRight]],
        'Y' => &[&[FromTopLeft, FromTopRight, StemLow]],
        'Z' => &[&LID, &BASE, &[FromTopRight, ToFootLeft]],
        '1' => &[&[Flag, StemHigh, StemLow]],
        '2' => &[
            &ROOF,
            &BASE,
            &[RightHigh, CutRightAbove, Bar, CutLeftBelow],
            &[LeftLow, LeftToe],
        ],
        '3' => &[
            &ROOF,
            &FLOOR,
            &[RightHigh, CutRightAbove, Bar, CutRightBelow, RightLow],
        ],
        '4' => &[&RIGHT, &[Four, LowBar]],
        '5' => &[
            &LID,
            &FLOOR,
            &[LeftTip, LeftHigh, CutLeftAbove, Bar, CutRightBelow],
            &[RightLow],
        ],
        '6' => &[
            &ROOF,
            &FLOOR,
            &[LeftHigh, LeftMid, LeftLow, BarLeft, Bar],
            &[CutRightBelow, RightLow],
        ],
        '7' => &[&LID, &[SlantRight]],
        '8' => &[
            &ROOF,
            &FLOOR,
            &[LeftHigh, RightHigh, LeftLow, RightLow, Bar],
            &[CutLeftAbove, CutRightAbove, CutLeftBelow, CutRightBelow],
        ],
        '9' => &[
            &ROOF,
            &FLOOR,
            &[RightHigh, RightMid, RightLow, BarRight, Bar],
            &[LeftHigh, CutLeftAbove],
        ],
        '/' => &[&[FromTopRight, ToFootLeft]],
        '-' => &[&[Bar]],
        '.' => &[&[Stop]],
        '>' => &[&[FromTopLeft, ToFootLeft]],
        '*' => &[
            &[FromTopLeft, FromTopRight, ToFootLeft, ToFootRight],
            &CROSS,
        ],
        _ => return None,
    };
    Some(parts.concat())
}

/// How wide `c` is with the space round it, a metre tall.
pub fn advance(c: char) -> f32 {
    match c {
        ' ' | '.' => 0.36,
        '*' | 'I' => 0.42,
        '1' | '-' => 0.56,
        'M' | 'W' => 0.8,
        _ => 0.76,
    }
}

/// The darkest `ink` of `colour`.
pub const FULL: u8 = 7;

/// Each channel carries this many strokes, then one bit of the ink.
const PER_CHANNEL: usize = 14;
const LEVELS: f32 = (1 << (PER_CHANNEL + 1)) as f32;

/// The colour that makes an instance of `surface::LETTER` read `c`, in `ink`
/// from 0, as pale as it goes, to `FULL`. `None` for a space, or a character
/// with no letter.
pub fn colour(c: char, ink: u8) -> Option<[f32; 3]> {
    let mut channels = [0, 1, 2].map(|k| u32::from(ink.min(FULL)) >> k & 1);
    for on in &mut channels {
        *on <<= PER_CHANNEL;
    }
    for s in strokes(c)? {
        channels[s as usize / PER_CHANNEL] |= 1 << (s as usize % PER_CHANNEL);
    }
    Some(channels.map(|bits| to_srgb(bits as f32 / LEVELS)))
}

/// The renderer takes colours in sRGB and hands surfaces linear ones.
pub fn to_srgb(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/-.>*";

    /// The strokes and the ink the shader reads back out of `colour`.
    fn read(colour: [f32; 3]) -> (u64, u8) {
        let mut strokes = 0;
        let mut ink = 0;
        for (k, c) in colour.into_iter().enumerate() {
            let linear = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
            let exact = linear * LEVELS;
            assert!((exact - exact.round()).abs() < 0.1, "{exact}");
            let bits = exact.round() as u64;
            strokes |= (bits & ((1 << PER_CHANNEL) - 1)) << (k * PER_CHANNEL);
            ink |= ((bits >> PER_CHANNEL) as u8) << k;
        }
        (strokes, ink)
    }

    #[test]
    fn every_letter_survives_the_renderer_s_colour_and_reads_apart() {
        let mut seen = std::collections::HashMap::new();
        for c in ALL.chars() {
            for ink in 0..=FULL {
                let (got, back) = read(colour(c, ink).expect("a letter"));
                assert_eq!(back, ink, "{c}");
                let want = strokes(c)
                    .into_iter()
                    .flatten()
                    .fold(0, |m, s| m | 1u64 << s as u64);
                assert_eq!(got, want, "{c}");
            }
            if let Some(other) = seen.insert(read(colour(c, 0).unwrap()).0, c) {
                assert_eq!((other, c), ('O', '0'));
            }
        }
    }

    #[test]
    fn the_shader_places_every_stroke() {
        let from = crate::SURFACES.find("const CUSTOM_STROKES").unwrap();
        let table = &crate::SURFACES[from..];
        let table = &table[..table.find(");\n").unwrap()];
        assert_eq!(table.matches("vec4<f32>(").count(), Four as usize + 1);
        let per = format!("const CUSTOM_PER_CHANNEL: u32 = {PER_CHANNEL}u;");
        assert!(crate::SURFACES.contains(&per));
    }
}
