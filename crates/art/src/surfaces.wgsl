// Ground and kit surfaces (art::surface). Written against lightrender's
// custom.wgsl. Every name here starts `custom_`.

// Halfway down the pitch: the pitch and outfield instances are centred
// here, so their own frame's z runs from it.
const CUSTOM_MID: f32 = 10.06;
const CUSTOM_LENGTH: f32 = 20.12;
const CUSTOM_LINE: f32 = 0.025;
const CUSTOM_WHITE: vec3<f32> = vec3<f32>(0.82, 0.82, 0.8);

// 1 on a painted line `half` either side of `d`, softened over a pixel.
fn custom_line(d: f32, half: f32, fw: f32) -> f32 {
    return 1.0 - smoothstep(half - fw, half + fw, abs(d));
}

// 1 between `lo` and `hi`, softened over a pixel.
fn custom_span(x: f32, lo: f32, hi: f32, fw: f32) -> f32 {
    return smoothstep(lo - fw, lo + fw, x) * (1.0 - smoothstep(hi - fw, hi + fw, x));
}

fn custom_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = custom_hash(vec2<i32>(i));
    let b = custom_hash(vec2<i32>(i + vec2<f32>(1.0, 0.0)));
    let c = custom_hash(vec2<i32>(i + vec2<f32>(0.0, 1.0)));
    let d = custom_hash(vec2<i32>(i + vec2<f32>(1.0, 1.0)));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// The creases at the end whose stumps stand at `z0`, `ahead` the way the
// batter there faces.
fn custom_creases(x: f32, z: f32, z0: f32, ahead: f32, fw: f32) -> f32 {
    let bowling = custom_line(z - z0, CUSTOM_LINE, fw) * custom_span(abs(x), -1.0, 1.32, fw);
    let popping = custom_line(z - (z0 + ahead * 1.22), CUSTOM_LINE, fw);
    let along = (z - z0) * ahead;
    let ret = custom_line(abs(x) - 1.32, CUSTOM_LINE, fw) * custom_span(along, -1.3, 1.22, fw);
    return max(max(bowling, popping), ret);
}

// Fade each scale of texture towards its mean as the camera pulls back.
fn custom_grain(p: vec2<f32>, footprint: f32) -> f32 {
    return (custom_noise(p) - 0.5) * (1.0 - smoothstep(0.45, 1.6, footprint));
}

fn custom_pitch(s: CustomIn) -> CustomOut {
    let p = s.p.xz;
    let x = p.x;
    let z = p.y + CUSTOM_MID;
    let fw = max(s.fw, 0.001);
    // Rolled clay with patches of stubble. The roller runs along the strip.
    let mottling = custom_noise(p * vec2<f32>(1.8, 1.1)) - 0.5;
    let roller = custom_grain(p * vec2<f32>(12.0, 0.85), fw * 2.0);
    let clods = custom_grain(p * 9.0, fw * 7.0);
    let grit = custom_grain(p * 66.0, fw * 45.0);
    let dust = custom_grain(p * 230.0, fw * 140.0);
    let stubble = smoothstep(0.06, 0.62, 0.26 * abs(x) + mottling + clods * 0.55 + roller * 0.3);
    var col = mix(s.base, vec3<f32>(0.138, 0.15, 0.046), stubble * 0.54);
    col *= 1.0 + 0.28 * mottling + 0.16 * roller + 0.19 * clods;

    // Spikes dig into the bowler's landing footmarks, with a second,
    // narrower patch where the batter takes guard at either end.
    let end = CUSTOM_MID - abs(p.y);
    let side = x * sign(p.y);
    let mark = vec2<f32>((side + 0.67) * 3.3, (end - 1.48) * 1.45);
    let guard = vec2<f32>((side - 0.07) * 2.8, end - 0.93);
    let worn = max(exp(-dot(mark, mark)), 0.8 * exp(-dot(guard, guard)));
    let scratches = custom_grain(vec2<f32>(x + z * 0.32, z) * vec2<f32>(41.0, 9.0), fw * 16.0);
    let scuff = smoothstep(0.13, 0.94, worn * (1.0 + clods + 0.85 * scratches + 0.48 * grit));
    col = mix(col, vec3<f32>(0.192, 0.103, 0.052), scuff * 0.86);

    // Fine broken fissures along dry patches and chalk worked into the dirt.
    let fracture = custom_noise(p * vec2<f32>(4.8, 2.7)) + 0.22 * clods + 0.09 * grit;
    let crack = custom_line(fracture - 0.53, 0.009, fw * 3.5)
        * smoothstep(0.05, 0.28, roller - mottling) * s.detail;
    col *= 1.0 + 0.59 * grit + 0.73 * dust + 0.19 * scratches - 0.5 * crack;
    let edge = max(fw * 0.32, 0.002);
    let lines = max(custom_creases(x, z, 0.0, 1.0, edge), custom_creases(x, z, CUSTOM_LENGTH, -1.0, edge));
    let paint = clamp(0.93 + 0.29 * grit + 0.21 * dust - scuff * 0.5, 0.0, 1.0);
    col = mix(col, CUSTOM_WHITE, lines * paint * step(0.5, s.n.y));
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_outfield(s: CustomIn) -> CustomOut {
    let p = s.p.xz;
    let fw = max(s.fw, 0.001);
    let r = length(p);
    // Crossing passes of the mower, following the rope at the boundary.
    let bands = sin(vec3<f32>(p.x, p.y, r) * 0.67);
    let cut = clamp(bands / (0.1 + fw * 0.72), vec3<f32>(-1.0), vec3<f32>(1.0));
    let stripe = mix(0.115 * cut.y + 0.069 * cut.x, 0.1 * cut.z, smoothstep(53.4, 54.1, r));
    let patches = custom_noise(p * 0.24) - 0.5;
    let tufts = custom_grain(p * 2.7, fw * 1.8);
    let thatch = custom_grain(p * 16.0, fw * 9.0);
    let blades = custom_grain(vec2<f32>(p.x - p.y * 0.5, p.y) * vec2<f32>(123.0, 54.0), fw * 48.0);
    var col = s.base * (1.0 + stripe + patches * 0.21 + tufts * 0.17);
    // Closely cropped square with neighbouring strips in different stages of preparation.
    let d = abs(p) - vec2<f32>(10.675, 12.56);
    let square = 1.0 - smoothstep(-fw - 0.07, fw + 0.07, max(d.x, d.y) + 0.09 * tufts);
    let strip = i32(floor(p.x / 3.05 + 0.5));
    let dry = custom_hash(vec2<i32>(strip, 4));
    let streak = custom_grain(p * vec2<f32>(9.0, 1.8), fw * 2.0);
    let straw = clamp(0.07 + 0.39 * dry + 0.22 * patches + 0.18 * streak + 0.18 * tufts, 0.0, 1.0);
    col = mix(col, mix(s.base, vec3<f32>(0.32, 0.27, 0.095), straw), square);
    col *= 1.0 + 0.34 * thatch + 0.79 * blades;
    col *= 1.0 - 0.25 * custom_line(r - 65.0, 0.11, fw + 0.1);

    // Thirty-yard fielding circle: straight sides and an arc around each wicket.
    let arc = vec2<f32>(abs(p.x), max(abs(p.y) - CUSTOM_MID, 0.0));
    let along = min(abs(p.y), CUSTOM_MID) + atan2(arc.y, max(arc.x, 0.001)) * 27.432;
    let dash = custom_line(fract(along / 4.42) - 0.5, 0.11, fw * 0.15);
    let line = custom_line(length(arc) - 27.432, 0.05, fw * 0.38) * min(1.0, 0.28 / fw);
    return CustomOut(mix(col, CUSTOM_WHITE, 0.78 * line * dash), vec3<f32>(0.0), 0.0);
}

// A painted wordmark and a pair of chevrons, viewed from inside the oval.
// Distances are in metres on the board so thin strokes soften at a distance.
fn custom_boards(s: CustomIn) -> CustomOut {
    let x = -s.p.x;
    let y = s.p.y;
    let fw = max(0.002, s.fw * 0.4);
    let v = custom_line(y, 0.27, fw);
    let top = custom_line(y - 0.222, 0.048, fw);
    let bottom = custom_line(y + 0.222, 0.048, fw);
    let mid = custom_line(y, 0.048, fw);
    let l = max(custom_line(x + 1.04, 0.061, fw), bottom * custom_line(x + 0.91, 0.19, fw));
    let i = custom_line(x + 0.56, 0.061, fw);
    let g = max(custom_line(x + 0.32, 0.057, fw),
        max(max(top, bottom) * custom_line(x + 0.175, 0.2, fw),
            max(mid * custom_line(x + 0.065, 0.09, fw), custom_line(x + 0.03, 0.055, fw) * step(y, 0.0))));
    let h = max(custom_line(abs(x - 0.36) - 0.154, 0.059, fw), mid * custom_line(x - 0.36, 0.15, fw));
    let t = max(custom_line(x - 0.89, 0.06, fw), top * custom_line(x - 0.89, 0.228, fw));
    let logo = custom_line(abs(abs(x) - 1.87 - abs(y) * 0.62) - 0.17, 0.087, fw);
    let ink = max(max(l, i), max(g, max(h, t))) * v;
    let edge = custom_line(y, 0.409, fw);
    var col = mix(s.base, vec3<f32>(0.94, 0.5, 0.07), logo * v);
    col = mix(col, vec3<f32>(0.92), ink) * edge;
    return CustomOut(col * 0.28, col * 0.81, 0.0);
}

const CUSTOM_SHIRTS = array<vec3<f32>, 8>(
    vec3<f32>(0.44, 0.48, 0.5), vec3<f32>(0.04, 0.14, 0.32),
    vec3<f32>(0.57, 0.33, 0.04), vec3<f32>(0.39, 0.053, 0.035),
    vec3<f32>(0.03, 0.21, 0.16), vec3<f32>(0.028, 0.045, 0.08),
    vec3<f32>(0.23, 0.34, 0.47), vec3<f32>(0.55, 0.52, 0.43)
);

// A row of seats, down the slope, and the space each has across. A slope is
// seen nearly edge on, so a metre down it looks this high.
const CUSTOM_ROW: f32 = 0.84;
const CUSTOM_SEAT: f32 = 0.52;
const CUSTOM_LOOKS: f32 = 0.47;

fn custom_shirt(packed: u32) -> vec3<f32> {
    let c = vec3<f32>(vec3<u32>(packed >> 10u, packed >> 5u, packed) & vec3<u32>(31u)) / 31.0;
    return pow(c, vec3<f32>(2.2));
}

// People from the shoulders up over the row in front, as they look from the
// middle. Whoever is glad gets up and waves. The colour packs what they are
// to do and the two sides' shirts, as `crowd::colour` has it.
fn custom_crowd(s: CustomIn) -> CustomOut {
    if s.n.y < 0.5 {
        return CustomOut(vec3<f32>(0.15, 0.17, 0.22), vec3<f32>(0.0), 0.0);
    }
    let packed = vec3<u32>(round(s.base * 32768.0));
    let solid = packed.x >> 14u;
    let batting = ((packed.x >> 13u) & 1u) == 1u;
    let roused = f32((packed.x >> 9u) & 15u) / 15.0;
    let beat = f32(packed.x & 511u) / 512.0;
    let ours = custom_shirt(packed.y);
    let theirs = custom_shirt(packed.z);

    let fw = max(0.006, s.fw * 0.3);
    let z = s.p.z + s.size.z * 0.5;
    let row = i32(floor(z / CUSTOM_ROW));
    let high = CUSTOM_ROW * CUSTOM_LOOKS;
    let group = custom_noise(s.p.xz * 0.46 + round(s.seed.xz));
    // The seats, and the dark between the rows.
    let v = fract(z / CUSTOM_ROW) * high;
    let along = fract(s.p.x / CUSTOM_SEAT + 0.5 * f32(row)) - 0.5;
    let seat = custom_line(along * CUSTOM_SEAT, 0.2, fw) * custom_line(v - 0.13, 0.12, fw);
    var col = mix(vec3<f32>(0.035, 0.037, 0.043), vec3<f32>(0.05, 0.085, 0.15), seat);
    // Those in this row, then over them those up to three rows in front.
    for (var k = 0; k < 4; k++) {
        let r = row - k;
        if r < i32(solid) { break; }
        let place = s.p.x / CUSTOM_SEAT + 0.5 * f32(r);
        let id = vec2<i32>(i32(floor(place)), r) + vec2<i32>(round(s.seed.xz));
        if custom_hash(id) < 0.03 + 0.26 * group { continue; }
        let pick = custom_hash(id + vec2<i32>(3, 77));
        let lean = custom_hash(id + vec2<i32>(7, 4)) - 0.5;
        let tall = custom_hash(id + vec2<i32>(31, 7));
        let follows = custom_hash(id + vec2<i32>(19, 53));
        var shirt = CUSTOM_SHIRTS[min(u32(pick * 8.0), 7u)];
        var joins = 0.6;
        if follows < 0.3 {
            shirt = ours * 0.62;
            joins = select(0.0, 1.0, batting);
        } else if follows < 0.52 {
            shirt = theirs * 0.62;
            joins = select(1.0, 0.0, batting);
        }
        shirt *= 0.7 + 0.5 * tall;
        let wave = sin(6.2832 * (beat + pick));
        let up = smoothstep(0.5 * lean + 0.25, 0.5 * lean + 0.75, roused)
            * step(custom_hash(id + vec2<i32>(43, 11)), joins);
        let x = (fract(place) - 0.5) * CUSTOM_SEAT - 0.07 * lean;
        let y = z * CUSTOM_LOOKS - f32(r) * high - 0.05 * tall - up * (0.27 + 0.05 * abs(wave));
        let skin = mix(vec3<f32>(0.5, 0.29, 0.18), vec3<f32>(0.09, 0.042, 0.022), fract(tall * 7.0));

        // Round shoulders, the light falling off down the back of the row.
        let q = max(abs(vec2<f32>(x, y + 0.34)) - vec2<f32>(0.11, 0.41), vec2<f32>(0.0));
        let body = 1.0 - smoothstep(0.09 - fw, 0.09 + fw, length(q));
        let lit = 0.45 + 0.6 * smoothstep(-0.25, 0.16, y);
        col = mix(col, shirt * lit, body);
        if up > 0.0 {
            // Both arms up, the sleeves to the elbow.
            let a = vec2<f32>(0.17, 0.1);
            let b = vec2<f32>(0.2 + 0.035 * wave, 0.1 + 0.42 * up);
            let p = vec2<f32>(abs(x), y);
            let u = clamp(dot(p - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
            let arm = 1.0 - smoothstep(0.036 - fw, 0.036 + fw, distance(p, mix(a, b, u)));
            col = mix(col, mix(shirt, skin * 1.1, step(0.45, u)), arm);
        }
        let h = vec2<f32>(x, (y - 0.285) * 0.84);
        let head = 1.0 - smoothstep(0.093 - fw, 0.093 + fw, length(h));
        let hair = select(vec3<f32>(0.028, 0.018, 0.014), vec3<f32>(0.24, 0.13, 0.05), pick > 0.8);
        // Down to the brow, or round the sides as well.
        let sides = select(0.0, 1.0, lean > 0.2) * smoothstep(0.052, 0.07, abs(x));
        var face = mix(skin * (1.0 - 0.25 * smoothstep(0.0, 0.09, abs(x))), hair,
            max(sides, smoothstep(0.038 - fw, 0.038 + fw, h.y)));
        let eyes = custom_line(abs(x) - 0.034, 0.012, fw) * custom_line(h.y - 0.008, 0.009, fw);
        face *= 1.0 - 0.7 * eyes * (1.0 - smoothstep(0.012, 0.03, fw));
        col = mix(col, face, head);
        if fract(pick * 13.0) < 0.27 {
            // A cap or a sun hat.
            let hat = select(vec3<f32>(0.62, 0.6, 0.54), shirt, follows < 0.52);
            let brim = custom_line(x, 0.135, fw) * custom_line(y - 0.325, 0.014, fw);
            let crown = custom_line(x, 0.092, fw) * custom_span(y, 0.325, 0.41, fw);
            col = mix(col, hat, max(brim, crown));
        }
        if follows < 0.52 && fract(follows * 97.0) < 0.05 {
            // A flag held up, in the side's colours.
            let stir = 0.02 * sin(x * 16.0 + 6.2832 * beat);
            let cloth = custom_line(x, 0.23, fw) * custom_line(y - 0.56 - stir, 0.12, fw);
            let band = custom_line(y - 0.56 - stir, 0.035, fw);
            col = mix(col, mix(shirt * 1.5, vec3<f32>(0.75), band), cloth);
        }
    }
    let crowd = (ours * 0.3 + theirs * 0.22) * 0.25 + vec3<f32>(0.085, 0.085, 0.092);
    col = mix(col, crowd, smoothstep(0.18, 0.6, fw));
    col *= (0.66 + 0.6 * group) * (1.0 - 0.55 * smoothstep(0.63, 1.0, z / s.size.z));
    let stairs = custom_line(s.p.x, 0.52, fw);
    let step_edge = custom_line(fract(z / CUSTOM_ROW * 2.0) - 0.5, 0.12, fw * 2.4);
    col = mix(col, vec3<f32>(0.21 + 0.16 * step_edge), stairs);
    let tunnel = custom_line(s.p.x, 1.18, fw) * custom_span(z, 2.1, 4.68, fw);
    col = mix(col, vec3<f32>(0.009, 0.011, 0.017), tunnel);
    return CustomOut(col, col * 0.12, 0.0);
}

fn custom_glass(s: CustomIn) -> CustomOut {
    let fw = max(0.003, s.fw * 0.48);
    let pane = s.p.x / 1.8;
    let variation = custom_hash(vec2<i32>(i32(floor(pane)), i32(round(s.seed.y))));
    let seam = custom_line(fract(pane + 0.5) - 0.5, 0.033, fw * 0.55);
    let rail = custom_line(s.p.y + 0.85, 0.064, fw);
    let frame = max(seam, rail);
    let glass = vec3<f32>(0.012, 0.037, 0.054) * (0.65 + variation);
    let reflection = (0.035 + 0.088 * variation) * smoothstep(-2.0, 1.6, s.p.y);
    return CustomOut(mix(glass, s.base, frame), vec3<f32>(0.), (1.0 - frame) * reflection);
}

// The words' own white, the same on the screen and on each letter's tile.
const CUSTOM_PAPER: vec3<f32> = vec3<f32>(0.91, 0.91, 0.89);
// How much of the screen's height is slats, for the batter to see the ball
// against. The rest is for words.
const CUSTOM_SLATS: f32 = 0.49;

fn custom_screen(s: CustomIn) -> CustomOut {
    let fw = max(0.003, s.fw * 0.4);
    let slat = custom_line(fract(s.p.x / 0.32) - 0.5, 0.039, fw / 0.32)
        * step(s.p.y, (CUSTOM_SLATS - 0.5) * s.size.y);
    let edge = s.size.xy * 0.5 - abs(s.p.xy);
    let panel = smoothstep(0.14 - fw, 0.14 + fw, min(edge.x, edge.y));
    let col = mix(vec3<f32>(0.09), CUSTOM_PAPER * (1.0 - slat * 0.17), panel);
    return CustomOut(col, col * 0.12, 0.0);
}

// Every stroke a letter can have, from end to end, on a letter one tall
// centred on the origin: `letters.rs` names them, in this order.
const CUSTOM_STROKES = array<vec4<f32>, 42>(
    vec4<f32>(-0.095, 0.405, 0.095, 0.405), vec4<f32>(-0.225, 0.405, -0.095, 0.405), vec4<f32>(0.095, 0.405, 0.225, 0.405),
    vec4<f32>(-0.225, 0.275, -0.095, 0.405), vec4<f32>(0.225, 0.275, 0.095, 0.405), vec4<f32>(-0.225, 0.275, -0.225, 0.13),
    vec4<f32>(0.225, 0.275, 0.225, 0.13), vec4<f32>(-0.225, 0.405, -0.225, 0.275), vec4<f32>(0.225, 0.405, 0.225, 0.275),
    vec4<f32>(-0.095, 0.0, 0.095, 0.0), vec4<f32>(-0.225, 0.0, -0.095, 0.0), vec4<f32>(0.095, 0.0, 0.225, 0.0),
    vec4<f32>(-0.225, 0.13, -0.225, -0.13), vec4<f32>(0.225, 0.13, 0.225, -0.13), vec4<f32>(-0.225, 0.13, -0.095, 0.0),
    vec4<f32>(0.225, 0.13, 0.095, 0.0), vec4<f32>(-0.225, -0.13, -0.095, 0.0), vec4<f32>(0.225, -0.13, 0.095, 0.0),
    vec4<f32>(-0.095, -0.405, 0.095, -0.405), vec4<f32>(-0.225, -0.405, -0.095, -0.405), vec4<f32>(0.095, -0.405, 0.225, -0.405),
    vec4<f32>(-0.225, -0.275, -0.095, -0.405), vec4<f32>(0.225, -0.275, 0.095, -0.405), vec4<f32>(-0.225, -0.13, -0.225, -0.275),
    vec4<f32>(0.225, -0.13, 0.225, -0.275), vec4<f32>(-0.225, -0.275, -0.225, -0.405), vec4<f32>(0.225, -0.275, 0.225, -0.405),
    vec4<f32>(-0.225, 0.405, 0.0, 0.0), vec4<f32>(0.225, 0.405, 0.0, 0.0), vec4<f32>(0.0, 0.0, -0.225, -0.405),
    vec4<f32>(0.0, 0.0, 0.225, -0.405), vec4<f32>(0.0, 0.405, 0.0, 0.0), vec4<f32>(0.0, 0.0, 0.0, -0.405),
    vec4<f32>(-0.225, 0.405, 0.0, -0.405), vec4<f32>(0.225, 0.405, 0.0, -0.405), vec4<f32>(0.0, -0.405, 0.0, -0.405),
    vec4<f32>(-0.14, 0.27, 0.0, 0.405), vec4<f32>(0.225, 0.0, 0.225, -0.13), vec4<f32>(0.0, 0.405, -0.24, -0.405),
    vec4<f32>(0.0, 0.405, 0.24, -0.405), vec4<f32>(-0.15, -0.17, 0.15, -0.17), vec4<f32>(0.225, 0.405, -0.16, -0.17)
);
const CUSTOM_PER_CHANNEL: u32 = 14u;

// Dark blue on the screen's white: far from the red of the ball.
const CUSTOM_INK: vec3<f32> = vec3<f32>(0.008, 0.022, 0.075);

// One letter, viewed from inside the oval. Its colour packs its strokes and
// its ink, as `letters::colour` has it.
fn custom_letter(s: CustomIn) -> CustomOut {
    let p = vec2<f32>(-s.p.x, s.p.y) / s.size.y;
    let packed = vec3<u32>(round(s.base * 32768.0));
    var d = 1.0;
    for (var i = 0u; i < 42u; i++) {
        if ((packed[i / CUSTOM_PER_CHANNEL] >> (i % CUSTOM_PER_CHANNEL)) & 1u) == 1u {
            let ends = CUSTOM_STROKES[i];
            let along = ends.zw - ends.xy;
            let u = clamp(dot(p - ends.xy, along) / max(dot(along, along), 0.000001), 0.0, 1.0);
            d = min(d, distance(p, ends.xy + along * u));
        }
    }
    let level = packed >> vec3<u32>(CUSTOM_PER_CHANNEL);
    let ink = mix(0.16, 1.0, f32(level.x + 2u * level.y + 4u * level.z) / 7.0);
    let fw = s.fw * 0.4 / s.size.y;
    let col = mix(CUSTOM_PAPER, CUSTOM_INK, ink * (1.0 - smoothstep(0.095 - fw, 0.095 + fw, d)));
    return CustomOut(col, col * 0.12, 0.0);
}

// All the grain and stitching use local metres so the pattern stays
// registered to the kit through the entire swing.
fn custom_willow(s: CustomIn) -> CustomOut {
    let warp = custom_noise(s.p.xy * vec2<f32>(24.0, 5.0));
    let u = s.p.x * 94.0 + 0.33 * warp + s.p.z * 8.0;
    let grain = custom_noise(vec2<f32>(u * 3.0, s.p.y * 3.0));
    let ray = custom_line(fract(u) - 0.5, 0.045, s.fw * 94.0);
    let detail = 1.0 - smoothstep(0.002, 0.01, s.fw);
    let wood = s.base * (0.88 + 0.21 * warp + detail * (0.34 * (grain - 0.5) - 0.28 * ray));
    return CustomOut(wood, vec3<f32>(0.0), 0.0);
}

fn custom_decal(s: CustomIn) -> CustomOut {
    let d = s.p.y - 0.75 * abs(s.p.x);
    let blue = custom_line(d + 0.036, 0.026, s.fw);
    let white = custom_line(d + 0.012, 0.006, s.fw);
    let gold = custom_line(d - 0.018, 0.009, s.fw);
    var col = mix(s.base, vec3<f32>(0.035, 0.38, 0.95), blue);
    col = mix(col, vec3<f32>(0.96), white);
    col = mix(col, vec3<f32>(0.98, 0.52, 0.04), gold);
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_glove(s: CustomIn) -> CustomOut {
    let edge = s.size.xy * 0.5 - abs(s.p.xy);
    let seam = custom_line(min(edge.x, edge.y) - 0.004, 0.0009, s.fw);
    let leather = custom_noise((s.p.xy + s.p.z) * 395.0);
    var col = s.base * (1.0 + (leather - 0.5) * 0.21 * s.detail - 0.24 * seam);
    let rib = fract(s.p.y / 0.027);
    let crease = custom_line(rib - 0.5, 0.064, s.fw / 0.027);
    let band = custom_line(s.p.z + 0.031, 0.013, s.fw);
    col = mix(col, vec3<f32>(0.035, 0.16, 0.48), band);
    col *= 1.0 - 0.48 * crease * s.detail;
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_ball(s: CustomIn) -> CustomOut {
    let d = abs(dot(s.p, vec3<f32>(0.8, 0.6, 0.0)));
    let fw = max(s.fw * 0.42, 0.0001);
    let ridge = custom_line(d, 0.0058, fw);
    let rows = custom_line(abs(d - 0.0032) - 0.0016, 0.00053, fw);
    let angle = atan2(s.p.z, s.p.x * 0.6 - s.p.y * 0.8);
    let stitches = smoothstep(-0.8, 0.1, sin(54.0 * angle + d * 1100.0));
    let thread = mix(0.5 * ridge, rows * stitches, 1.0 - smoothstep(0.001, 0.004, fw));
    let grain = custom_grain((s.p.xy + s.p.z) * 380.0, fw * 380.0);
    let leather = s.base * (1.0 + 0.22 * grain - 0.23 * ridge * s.detail);
    let col = mix(leather, vec3<f32>(0.85, 0.69, 0.5), thread * s.detail);
    // Some light of its own, to be seen in the shade of the stands.
    return CustomOut(col, col * 0.4, 0.0);
}

fn custom_surface(s: CustomIn) -> CustomOut {
    switch s.slot {
        case 0u: { return custom_pitch(s); }
        case 1u: { return custom_outfield(s); }
        case 2u: { return custom_boards(s); }
        case 3u: { return custom_crowd(s); }
        case 4u: { return custom_willow(s); }
        case 5u: { return custom_decal(s); }
        case 7u: { return custom_glove(s); }
        case 8u: { return custom_ball(s); }
        case 9u: { return custom_glass(s); }
        case 10u: { return custom_screen(s); }
        case 11u: { return custom_letter(s); }
        default: { return CustomOut(s.base, vec3<f32>(0.0), 0.0); }
    }
}
