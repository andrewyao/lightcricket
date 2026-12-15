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

fn custom_pitch(s: CustomIn) -> CustomOut {
    let x = s.p.x;
    let z = s.p.z + CUSTOM_MID;
    let fw = max(s.fw, 0.003);
    // Rolled clay, faintly grassed, flecked.
    let grain = custom_noise(vec2<f32>(x, z) * 7.0) * 0.6 + custom_noise(vec2<f32>(x, z) * 1.3) * 0.4;
    var col = s.base * (0.86 + 0.24 * grain);
    let grass = custom_noise(vec2<f32>(x * 3.0, z * 0.7) + vec2<f32>(9.0, 2.0));
    col = mix(col, vec3<f32>(0.2, 0.26, 0.1), 0.25 * grass * s.detail);
    // Worn where the bowlers land and the batters stand.
    let end = min(abs(z - 1.6), abs(z - 18.52));
    let wear = exp(-0.54 * end * end - 1.35 * x * x);
    let grit = custom_noise(s.p.xz * 65.0);
    let scuff = custom_noise(s.p.xz * vec2<f32>(18.0, 7.0));
    let flecks = mix(0.5, grit, 1.0 - smoothstep(0.006, 0.024, fw));
    let dust = clamp(wear * (0.2 + 0.65 * scuff + 0.4 * (grain - 0.5)), 0.0, 0.88);
    col = mix(col, vec3<f32>(0.25, 0.16, 0.085), dust);
    col *= 0.74 + 0.52 * flecks + 0.25 * (scuff - 0.5) * s.detail;
    let lines = max(custom_creases(x, z, 0.0, 1.0, fw), custom_creases(x, z, CUSTOM_LENGTH, -1.0, fw));
    col = mix(col, CUSTOM_WHITE * (0.77 + 0.4 * flecks), lines * select(1.0, 0.0, s.n.y < 0.5));
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_outfield(s: CustomIn) -> CustomOut {
    let x = s.p.x;
    let z = s.p.z + CUSTOM_MID;
    // Mown in broad stripes across the ground, the square cut finer. Their
    // edges soften over a pixel or two, so they never crawl.
    let k = 6.2831853 / 7.0;
    let mown = clamp(sin(z * k) / max(s.fw * k * 1.5, 1e-4), -1.0, 1.0);
    let stripe = mix(0.91, 1.09, 0.5 + 0.5 * mown);
    let square = 1.0 - smoothstep(10.0, 13.0, length(vec2<f32>(x * 1.1, (z - CUSTOM_MID) * 0.62)));
    // Patchy turf, the finer patches fading out before they would shimmer.
    let fine = 1.0 - smoothstep(0.15, 0.5, s.fw);
    let turf = custom_noise(vec2<f32>(x, z) * 0.15) * 0.7
        + (custom_noise(vec2<f32>(x, z) * 0.9) - 0.5) * 0.3 * fine + 0.15;
    var col = s.base * mix(stripe, 1.05, square) * (0.76 + 0.46 * turf);
    let blades = custom_noise(s.p.xz * vec2<f32>(52.0, 26.0));
    col *= 1.0 + 0.6 * (blades - 0.5) * s.detail;
    // The rope's ring of trodden grass, and paler turf toward the edge.
    let r = length(vec2<f32>(x, z - CUSTOM_MID));
    col = mix(col, col * vec3<f32>(1.05, 1.0, 0.85), smoothstep(55.0, 70.0, r) * 0.6);
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

const CUSTOM_BRANDS: array<vec3<f32>, 6> = array<vec3<f32>, 6>(
    vec3<f32>(0.75, 0.04, 0.03),
    vec3<f32>(0.02, 0.12, 0.6),
    vec3<f32>(0.9, 0.55, 0.02),
    vec3<f32>(0.02, 0.4, 0.12),
    vec3<f32>(0.04, 0.04, 0.05),
    vec3<f32>(0.5, 0.04, 0.45),
);

// Lit panels along the rope: a colour per panel, light bars for lettering.
fn custom_boards(s: CustomIn) -> CustomOut {
    let along = s.p.x + s.p.z;
    let panel = floor(along / 6.0);
    let pick = custom_hash(vec2<i32>(i32(panel), i32(floor(s.seed.x * 0.1 + s.seed.z * 0.1))));
    let brand = CUSTOM_BRANDS[min(u32(pick * 6.0), 5u)];
    let u = fract(along / 6.0);
    let v = s.p.y / max(s.size.y, 0.01) + 0.5;
    let letters = step(0.5, custom_hash(vec2<i32>(i32(floor(along * 2.2)), i32(panel))))
        * custom_span(u, 0.15, 0.85, 0.01) * custom_span(v, 0.3, 0.7, 0.02);
    let face = select(0.0, 1.0, abs(s.n.y) < 0.5);
    let col = mix(brand, vec3<f32>(0.95), letters);
    return CustomOut(col * 0.3, col * 1.6 * face, 0.0);
}

// Seated spectators on a stand's raked top face, whose own frame runs x
// along the stand and z up its slope: a head and shoulders per seat, rows
// climbing the stand, shirts every colour, a few seats empty. Past where a
// seat spans a few pixels, the crowd blurs to its average.
fn custom_crowd(s: CustomIn) -> CustomOut {
    if s.n.y < 0.5 {
        return CustomOut(s.base, vec3<f32>(0.0), 0.0);
    }
    let seat = vec2<f32>(s.p.x / 0.55, s.p.z / 0.8);
    let cell = floor(seat);
    let f = fract(seat);
    let id = vec2<i32>(cell) + vec2<i32>(i32(s.seed.x), i32(s.seed.z));
    let shirt = vec3<f32>(
        custom_hash(id + vec2<i32>(31, 7)),
        custom_hash(id + vec2<i32>(3, 77)),
        custom_hash(id + vec2<i32>(91, 13)),
    );
    let body = custom_span(f.x, 0.15, 0.85, 0.06) * custom_span(f.y, 0.1, 0.6, 0.06);
    let head = 1.0 - smoothstep(0.1, 0.16, length(f - vec2<f32>(0.5, 0.78)));
    let skin = mix(vec3<f32>(0.6, 0.4, 0.28), vec3<f32>(0.15, 0.08, 0.05), custom_hash(id + vec2<i32>(5, 5)));
    var near = s.base;
    if custom_hash(id) > 0.08 {
        near = mix(near, shirt * shirt * 0.52 + 0.04, body);
        near = mix(near, skin, head);
    }
    let blur = custom_noise(s.p.xz * 1.8 + s.seed.xz);
    let far = mix(vec3<f32>(0.2, 0.18, 0.2), vec3<f32>(0.34, 0.27, 0.24), blur);
    let col = mix(near, far, smoothstep(0.16, 0.62, s.fw));
    let aisle = custom_line(s.p.x, 0.54, s.fw);
    let rail = custom_line(abs(s.p.z) - 5.0, 0.47, s.fw);
    let seats = mix(col, vec3<f32>(0.24, 0.26, 0.29), max(aisle,rail));
    return CustomOut(seats, seats * 0.06, 0.0);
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

fn custom_padding(s: CustomIn) -> CustomOut {
    let edge = s.size.xy * 0.5 - abs(s.p.xy);
    let seam = custom_line(min(edge.x, edge.y) - 0.004, 0.0009, s.fw);
    let leather = custom_noise((s.p.xy + s.p.z) * 395.0);
    var col = s.base * (1.0 + (leather - 0.5) * 0.21 * s.detail - 0.24 * seam);
    if s.slot == 7u {
        let rib = fract(s.p.y / 0.027);
        let crease = custom_line(rib - 0.5, 0.064, s.fw / 0.027);
        let band = custom_line(s.p.z + 0.031, 0.013, s.fw);
        col = mix(col, vec3<f32>(0.035, 0.16, 0.48), band);
        col *= 1.0 - 0.48 * crease * s.detail;
    }
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_ball(s: CustomIn) -> CustomOut {
    let d = abs(dot(s.p, vec3<f32>(0.8, 0.6, 0.0)));
    let seam = custom_line(d - 0.0028, 0.0011, s.fw);
    let thread = smoothstep(-0.8, 0.1, sin(32.0 * atan2(s.p.z, s.p.x * 0.6 - s.p.y * 0.8)));
    let col = mix(s.base, vec3<f32>(0.88, 0.76, 0.58), seam * thread * s.detail);
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_surface(s: CustomIn) -> CustomOut {
    switch s.slot {
        case 0u: { return custom_pitch(s); }
        case 1u: { return custom_outfield(s); }
        case 2u: { return custom_boards(s); }
        case 3u: { return custom_crowd(s); }
        case 4u: { return custom_willow(s); }
        case 5u: { return custom_decal(s); }
        case 6u, 7u: { return custom_padding(s); }
        case 8u: { return custom_ball(s); }
        default: { return CustomOut(s.base, vec3<f32>(0.0), 0.0); }
    }
}
