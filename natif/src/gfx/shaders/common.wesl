// Helpers shared by the game's materials.

/// State of the weather, the same for every material of the world
struct Climate {
    /// x: wetness, y: snow cover, z: puddle level, w: rain falling now
    ground: vec4<f32>,
    /// xy: wind direction * strength, z: storm 0..1, w: night 0..1
    wind: vec4<f32>,
    /// xyz: towards the sun, w: how much of it comes through the clouds
    sun: vec4<f32>,
    /// x: autumn, y: dry country of the south
    season: vec4<f32>,
}

/// Share of the sky that a place of the ground still sees between what stands around it. `land`: one over the size of the land
fn open_sky(map: texture_2d<f32>, how: sampler, at: vec2<f32>, land: f32) -> f32 {
    return textureSampleLevel(map, how, at * land + 0.5, 0.0).x;
}
/// What surrounds a place, see bounce.rs
struct Around {
    /// Light that the sunlit things around send on the surface (lux, by clear weather)
    light: vec3<f32>,
    /// Share of the sky it still sees, 1 in the open
    sky: f32,
}
/// `land`: one over the size of the land. Four storeys of light and sky, then four of its direction and of the ground
fn surroundings(map: texture_3d<f32>, how: sampler, p: vec3<f32>, n: vec3<f32>, land: f32) -> Around {
    // Read a little before the surface, out of the wall it belongs to
    let q = p + n * 1.5;
    let uv = q.xz * land + 0.5;
    let base = textureSampleLevel(map, how, vec3(uv, 4.5 / 8.0), 0.0).w;
    let h = q.y - base;
    let level = select(select(2.0 + (h - 7.5) / 6.5, 1.0 + (h - 3.2) / 4.3, h < 7.5), (h - 0.8) / 2.4, h < 3.2);
    let storey = clamp(level, 0.0, 3.0);
    let here = textureSampleLevel(map, how, vec3(uv, (storey + 0.5) / 8.0), 0.0);
    let side = textureSampleLevel(map, how, vec3(uv, (storey + 4.5) / 8.0), 0.0).xyz;
    // High above the last storey, and deep under the ground, nothing is known
    let known = (1.0 - smoothstep(17.0, 36.0, h)) * smoothstep(-5.0, -2.0, h);
    var out: Around;
    out.light = here.rgb * max(1.0 + 2.0 * dot(side, n), 0.0) * known;
    // A wall never sees more than half of the sky: that half is its whole
    out.sky = mix(1.0, saturate(here.a * mix(1.9, 1.0, saturate(n.y))), known);
    return out;
}
fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn hash22(p: vec2<f32>) -> vec2<f32> {
    var q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}

/// Colour cast of the vegetation at a place. The ground and the blades both use it, so that they match.
fn meadow_tint(noise: vec4<f32>, broad: vec4<f32>, season: vec4<f32>) -> vec3<f32> {
    let lush = smoothstep(0.35, 0.65, broad.x * 0.6 + noise.y * 0.4);
    let warm = smoothstep(0.45, 0.75, broad.y);
    var tint = mix(vec3(1.18, 1.04, 0.80), vec3(0.66, 0.88, 0.80), lush);
    tint = mix(tint, vec3(1.55, 1.22, 0.80), warm * 0.55);
    // Autumn turns the grass to gold in patches, the south dries it
    tint = mix(tint, mix(vec3(1.42, 1.02, 0.58), vec3(1.95, 1.12, 0.52), warm), season.x * (0.55 + 0.45 * smoothstep(0.35, 0.6, broad.z)));
    tint = mix(tint, mix(vec3(1.62, 1.22, 0.92), vec3(2.35, 1.62, 1.12), warm), season.y * (0.60 + 0.40 * smoothstep(0.6, 0.35, broad.z)));
    // Real grass is less yellow than paint
    return tint * vec3(0.90, 0.98, 1.16) * (0.82 + noise.x * 0.36);
}

/// Wild flowers of a meadow at a place: their colour, and their share of the stems. They grow in families that melt
/// into each other: poppies, daisies, buttercups, cornflowers. The blades and the ground beyond them both use it.
fn blooming(family: vec4<f32>, season: vec4<f32>) -> vec4<f32> {
    let k = family.y * 0.7 + family.z * 0.3;
    var hue = mix(vec3(0.66, 0.035, 0.015), vec3(0.80, 0.77, 0.66), smoothstep(0.42, 0.45, k));
    hue = mix(hue, vec3(0.82, 0.52, 0.03), smoothstep(0.49, 0.52, k));
    hue = mix(hue, vec3(0.30, 0.14, 0.62), smoothstep(0.56, 0.59, k));
    let share = smoothstep(0.38, 0.60, family.x) * (1.0 - season.x * 0.85);
    return vec4(hue, share);
}

/// Where to read the noise that shapes the sky of a storm, seen in a direction
fn storm_place(dir: vec3<f32>) -> vec2<f32> {
    return dir.xz / (max(dir.y, 0.0) + 0.22) * 0.085 + 0.31;
}
/// Light of a stormy sky, as a share of the light of an even grey one: slate-blue decks, torn here and there by
/// a cold white gap, mostly on the side of the sun. The clouds use it, and the wet road that mirrors them.
/// `broad`, `fine`: noise at the place above, and at three times this place
fn storm_sky(dir: vec3<f32>, broad: vec4<f32>, fine: vec4<f32>, sun: vec3<f32>) -> vec3<f32> {
    let side = dot(normalize(dir.xz + vec2(0.0001)), normalize(sun.xz + vec2(0.0001)));
    let shape = broad.x * 0.62 + fine.y * 0.38 + side * 0.075;
    let gap = smoothstep(0.52, 0.70, shape);
    let edge = smoothstep(0.42, 0.56, shape) * (1.0 - gap);
    let folds = 0.62 + 0.9 * smoothstep(0.25, 0.75, fine.x * 0.6 + broad.z * 0.4);
    let deck = vec3(0.135, 0.175, 0.245) * folds;
    // Behind the hills the rain has already passed: a paler band
    let low = pow(1.0 - saturate(dir.y), 9.0);
    return deck + vec3(0.30, 0.36, 0.45) * edge * folds + vec3(2.5, 2.7, 2.95) * gap * (0.7 + fine.z * 0.6) + vec3(0.34, 0.41, 0.50) * low;
}

/// How deep the eye goes into a surface before it meets its relief: 0 at the top, 1 at the bottom of the joints.
/// `run`: how far the picture slides between the two
fn sink(maps: texture_2d_array<f32>, how: sampler, uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>, run: vec2<f32>, steps: i32) -> f32 {
    var last = 0.0;
    var above = 1.0 - textureSampleGrad(maps, how, uv, layer, dx, dy).a;
    for (var i = 1; i <= steps; i++) {
        let level = f32(i) / f32(steps);
        let gap = 1.0 - textureSampleGrad(maps, how, uv - run * level, layer, dx, dy).a - level;
        if gap <= 0.0 { return mix(last, level, saturate(above / max(above - gap, 0.0001))); }
        above = gap;
        last = level;
    }
    return 1.0;
}
/// Shadow that the relief casts on itself: 1 in the light, 0 behind a taller neighbour.
/// `run`: how far the light slides over the picture between the top and the bottom
fn overshadow(maps: texture_2d_array<f32>, how: sampler, uv: vec2<f32>, layer: u32, dx: vec2<f32>, dy: vec2<f32>, run: vec2<f32>, deep: f32) -> f32 {
    var hidden = 0.0;
    for (var i = 1; i <= 5; i++) {
        let up = f32(i) / 5.0;
        let level = deep * (1.0 - up);
        let top = 1.0 - textureSampleGrad(maps, how, uv + run * deep * up, layer, dx, dy).a;
        hidden = max(hidden, (level - top) * (1.2 - up * 0.6));
    }
    return 1.0 - smoothstep(0.02, 0.20, hidden);
}

/// Unpacks normal xy + roughness + occlusion
fn tangent_normal(s: vec4<f32>) -> vec3<f32> {
    let xy = s.xy * 2.0 - 1.0;
    return vec3(xy, sqrt(max(1.0 - dot(xy, xy), 0.02)));
}

/// Rain drops hitting still water: slope of the rings
fn ripples(p: vec2<f32>, time: f32) -> vec2<f32> {
    var slope = vec2(0.0);
    for (var k = 0; k < 3; k++) {
        let q = p * (1.0 + f32(k) * 0.37) + f32(k) * 17.3;
        let cell = floor(q);
        let h = hash22(cell + f32(k) * 7.0);
        let age = fract(time * (0.9 + h.x * 0.5) + h.y);
        let d = fract(q) - 0.5 - (h - 0.5) * 0.4;
        let r = length(d);
        let ring = (r - age * 0.42) * 30.0;
        slope += d / max(r, 0.01) * sin(ring) * exp(-ring * ring * 0.12) * (1.0 - age) * (1.0 - age);
    }
    return slope;
}

/// Light of a lamp mirrored by wet ground (cd/m2). `m`: the ground in detail, `rough`: of its film of water.
/// At a grazing angle the reflection stretches towards the eye by itself: that is what draws the streaks
fn glint(p: vec3<f32>, m: vec3<f32>, eye: vec3<f32>, rough: f32, lamp: vec4<f32>, light: vec3<f32>) -> vec3<f32> {
    let to = lamp.xyz - p;
    let d2 = dot(to, to);
    let d = sqrt(d2);
    let l = to / d;
    let nl = dot(m, l);
    if nl <= 0.0 { return vec3(0.0); }
    let h = normalize(l + eye);
    let nh = saturate(dot(m, h));
    let nv = max(dot(m, eye), 0.04);
    // A lamp that has a size makes a wider spot, not a brighter one
    let a = saturate(rough * rough + lamp.w / (3.0 * d));
    let a2 = a * a;
    let q = nh * nh * (a2 - 1.0) + 1.0;
    let spread = rough * rough / a;
    let lobe = a2 / (3.14159265 * q * q) * spread * spread;
    let k = a * 0.5;
    let shade = 1.0 / ((nl * (1.0 - k) + k) * (nv * (1.0 - k) + k) * 4.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(dot(h, eye)), 5.0);
    return light * (lobe * shade * fresnel * nl / d2);
}

/// Crystals of the snow: now and then one of them faces the sun and flashes. xyz: its normal, w: 1 on a crystal.
/// Their size follows the distance, so that they neither merge nor flicker
fn glitter(p: vec3<f32>, n: vec3<f32>, distance: f32) -> vec4<f32> {
    let size = 0.007 * exp2(floor(log2(max(distance, 2.0) / 2.0)));
    let cell = floor((p.xz + p.y * vec2(0.71, 0.53)) / size);
    let h = hash22(cell + size * 1000.0);
    if h.x < 0.982 || distance > 70.0 { return vec4(n, 0.0); }
    let lean = hash22(cell.yx + 17.0) - 0.5;
    return vec4(normalize(n + vec3(lean.x, 0.0, lean.y) * 1.5), 1.0 - smoothstep(35.0, 70.0, distance));
}

/// Wet look: water fills the pores, darkens the surface and smooths it
fn soak(color: vec3<f32>, wet: f32, porosity: f32) -> vec3<f32> {
    return mix(color, pow(max(color, vec3(0.0)), vec3(1.35)) * 0.62, wet * porosity);
}
