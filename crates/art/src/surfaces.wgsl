// The ground's surfaces (art::surface). Written against lightrender's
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
    let ends = exp(-pow((z - 1.6) / 1.2, 2.0)) + exp(-pow((z - 18.5) / 1.4, 2.0));
    let footmarks = ends * exp(-pow(x / 0.9, 2.0));
    col = mix(col, vec3<f32>(0.32, 0.24, 0.15), clamp(footmarks * (0.45 + 0.3 * grain), 0.0, 0.7));
    let lines = max(custom_creases(x, z, 0.0, 1.0, fw), custom_creases(x, z, CUSTOM_LENGTH, -1.0, fw));
    col = mix(col, CUSTOM_WHITE, lines * select(1.0, 0.0, s.n.y < 0.5));
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_outfield(s: CustomIn) -> CustomOut {
    let x = s.p.x;
    let z = s.p.z + CUSTOM_MID;
    // Mown in broad stripes across the ground, the square cut finer. Their
    // edges soften over a pixel or two, so they never crawl.
    let k = 6.2831853 / 7.0;
    let mown = clamp(sin(z * k) / max(s.fw * k * 1.5, 1e-4), -1.0, 1.0);
    let stripe = mix(0.95, 1.04, 0.5 + 0.5 * mown);
    let square = 1.0 - smoothstep(10.0, 13.0, length(vec2<f32>(x * 1.1, (z - CUSTOM_MID) * 0.62)));
    // Patchy turf, the finer patches fading out before they would shimmer.
    let fine = 1.0 - smoothstep(0.15, 0.5, s.fw);
    let turf = custom_noise(vec2<f32>(x, z) * 0.15) * 0.7
        + (custom_noise(vec2<f32>(x, z) * 0.9) - 0.5) * 0.3 * fine + 0.15;
    var col = s.base * mix(stripe, 1.05, square) * (0.94 + 0.1 * turf);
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
        near = mix(near, shirt * shirt * 0.75 + 0.04, body);
        near = mix(near, skin, head);
    }
    let blur = custom_noise(s.p.xz * 0.4 + s.seed.xz);
    let far = mix(vec3<f32>(0.2, 0.18, 0.2), vec3<f32>(0.34, 0.27, 0.24), blur);
    let col = mix(near, far, smoothstep(0.05, 0.16, s.fw));
    return CustomOut(col, vec3<f32>(0.0), 0.0);
}

fn custom_surface(s: CustomIn) -> CustomOut {
    switch s.slot {
        case 0u: { return custom_pitch(s); }
        case 1u: { return custom_outfield(s); }
        case 2u: { return custom_boards(s); }
        case 3u: { return custom_crowd(s); }
        default: { return CustomOut(s.base, vec3<f32>(0.0), 0.0); }
    }
}
