// Helpers shared by the game's materials.

/// State of the weather, the same for every material of the world
struct Climate {
    /// x: wetness, y: snow cover, z: puddle level, w: rain falling now
    ground: vec4<f32>,
    /// xy: wind direction * strength, z: unused, w: night 0..1
    wind: vec4<f32>,
    /// xyz: towards the sun, w: how much of it comes through the clouds
    sun: vec4<f32>,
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
fn meadow_tint(noise: vec4<f32>, broad: vec4<f32>) -> vec3<f32> {
    let lush = smoothstep(0.35, 0.65, broad.x * 0.6 + noise.y * 0.4);
    let warm = smoothstep(0.45, 0.75, broad.y);
    var tint = mix(vec3(1.06, 1.0, 0.84), vec3(0.78, 0.92, 0.86), lush);
    tint = mix(tint, vec3(1.2, 1.04, 0.78), warm * 0.5);
    return tint * (0.82 + noise.x * 0.36);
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
