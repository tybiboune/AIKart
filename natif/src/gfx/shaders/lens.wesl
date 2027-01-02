// The glass of the camera under the weather: fine beads, drops that bend the light and run down,
// flakes that melt, and the curtains of rain too far to be drawn one drop at a time.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import package::gfx::shaders::common::{hash21, hash22};

const DROPS: i32 = 72;
struct Lens {
    /// x: rain falling now, y: snow falling now, z: fine beads left on the glass, w: time
    state: vec4<f32>,
    /// x: middle of the path, y: height reached, z: radius, w: strength of the trail
    drops: array<vec4<f32>, 72>,
    /// x: where the trail starts, y: seed, z: 0 fresh flake .. 1 water, w: slant of the path
    tails: array<vec4<f32>, 72>,
    /// x: contrast of the print, y: how far the deepest shadows stay open, z: colour left in the shade
    grade: vec4<f32>,
}
@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> lens: Lens;

/// The print: more contrast about the middle grey. Being a power, it deepens the shadows without ever closing
/// them, and leaves the bright end to the tone curve
fn develop(c: vec3<f32>) -> vec3<f32> {
    let l = max(dot(c, vec3(0.2126, 0.7152, 0.0722)), 0.0);
    // Livelier colours, that bend before they break: a channel that would fall to nothing stops on a soft floor,
    // otherwise a red or a green loses all its shape and ends on a hard line
    // Leaves and grass are lively enough by themselves: more would turn them to lime
    let top = max(c.r, max(c.g, c.b)) + 0.00001;
    let leafy = smoothstep(0.80, 1.05, c.g / (c.r + 0.00001)) * smoothstep(0.25, 0.75, (min(c.r, c.g) - c.b) / top);
    let lively = l + (c * mix(vec3(1.0), vec3(1.07, 0.965, 1.08), leafy) - l) * mix(1.20, 0.95, leafy);
    let low = max(lively.r, max(lively.g, lively.b)) * 0.045 + 0.00001;
    let rich = select(lively, low + max(lively, vec3(0.0)) * max(lively, vec3(0.0)) / (4.0 * low), lively < vec3(2.0 * low));
    let gain = pow((l + lens.grade.y) / (0.18 + lens.grade.y), lens.grade.x - 1.0);
    let print_ = rich * min(gain, mix(1.0, 1.32, smoothstep(0.18, 0.9, l)));
    // The shade keeps to greys instead of the blue of the sky. Made here rather than by the engine, whose zones of
    // shadows and middle tones meet on a hard line
    let level = (print_.r + print_.g + print_.b) / 3.0;
    return mix(vec3(dot(print_, vec3(0.2126, 0.7152, 0.0722))), print_, mix(lens.grade.z, 1.0, smoothstep(0.03, 0.34, level)));
}

fn scene(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(screen, screen_sampler, clamp(uv, vec2(0.0003, 0.0005), vec2(0.9997, 0.9995)), 0.0).rgb;
}
/// The picture as sharp as before its smoothing over time. The edges gain contrast, but never a halo: the result
/// stays close to what the neighbours already hold
fn crisp(uv: vec2<f32>) -> vec3<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(screen));
    let c = scene(uv);
    let a = scene(uv + vec2(texel.x, 0.0));
    let b = scene(uv - vec2(texel.x, 0.0));
    let d = scene(uv + vec2(0.0, texel.y));
    let e = scene(uv - vec2(0.0, texel.y));
    let low = min(c, min(min(a, b), min(d, e)));
    let high = max(c, max(max(a, b), max(d, e)));
    // Round the lamps and the sparks the difference is no detail: nothing to sharpen
    let range = (high - low) / (high + low + 0.0001);
    let strength = 0.19 * (1.0 - smoothstep(vec3(0.35), vec3(0.85), range));
    return clamp(c + (c - (a + b + d + e) * 0.25) * strength * 2.0, low * 0.92, high * 1.08);
}
/// Speed: the ground close to the wheels and the edges of the view run towards the eye. The race itself stays sharp
fn rush(uv: vec2<f32>, still: vec3<f32>) -> vec3<f32> {
    let aside = abs(uv.x - 0.5);
    let low = smoothstep(0.70, 1.02, uv.y) * smoothstep(0.24, 0.46, aside);
    let edge = 0.07 * smoothstep(0.40, 0.5, aside) * smoothstep(0.42, 0.75, uv.y);
    let much = lens.grade.w * max(low, edge);
    if much < 0.02 { return still; }
    let run = (uv - vec2(0.5, 0.40)) * 0.030 * much;
    let start = hash21(uv * 913.0) * 0.6;
    var sum = vec3(0.0);
    for (var k = 0; k < 12; k++) { sum += scene(uv - run * ((f32(k) + start) / 12.0)); }
    return mix(still, sum / 12.0, saturate(much * 5.0));
}
/// What a drop shows: the scene through thick water, never sharper than the picture itself
fn watery(uv: vec2<f32>, reach: f32) -> vec3<f32> {
    let aspect = vec2<f32>(textureDimensions(screen));
    let s = vec2(reach * aspect.y / aspect.x, reach);
    var sum = scene(uv) * 2.0;
    for (var k = 0; k < 8; k++) {
        let a = f32(k) * 0.785 + 0.2;
        sum += min(scene(uv + vec2(cos(a), sin(a)) * s * select(1.0, 0.55, k % 2 == 0)), vec3(1.6));
    }
    return sum * 0.1;
}
fn wander(y: f32, seed: f32) -> f32 {
    return 0.006 * sin(y * 23.0 + seed * 40.0) + 0.0032 * sin(y * 57.0 + seed * 91.0);
}

/// A star of ice: six arms with their branches, in a circle of radius 1
fn crystal(q: vec2<f32>, seed: f32) -> f32 {
    let a = atan2(q.y, q.x) + seed * 6.283;
    let sector = 1.0471976;
    let b = abs(fract(a / sector + 0.5) - 0.5) * sector;
    let r = length(q);
    let p = r * vec2(cos(b), sin(b));
    var d = abs(p.y) - 0.045 * (1.2 - r);
    for (var k = 1; k < 4; k++) {
        let at = f32(k) * 0.25;
        let e = p - vec2(at, 0.0);
        let along = clamp(dot(e, vec2(0.5, 0.866)), 0.0, 0.34 * (1.1 - at));
        d = min(d, length(e - vec2(0.5, 0.866) * along) - 0.035);
    }
    return smoothstep(0.07, -0.01, d) * smoothstep(1.0, 0.92, r);
}

fn crust(q: vec2<f32>) -> f32 {
    let i = floor(q);
    let f = fract(q);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x), mix(hash21(i + vec2(0.0, 1.0)), hash21(i + 1.0), u.x), u.y);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let size = vec2<f32>(textureDimensions(screen));
    let aspect = size.x / size.y;
    let beads = lens.state.z;
    if beads < 0.004 && lens.drops[0].z <= 0.0 {
        return vec4(develop(rush(uv, crisp(uv))), 1.0);
    }
    let time = lens.state.w;
    let p = vec2(uv.x * aspect, uv.y);

    // Place inside the drop that covers this point: xy in its circle, z: covering, w: its radius
    var cap = vec4(0.0);
    var slide = vec2(0.0);
    var wiped = 0.0;
    var ice = 0.0;
    var sheen = 0.0;

    // Fine beads: each cell of the glass gets one, that dries and comes back elsewhere. Fewer in the middle.
    let middle = smoothstep(0.12, 0.75, length((uv - vec2(0.5, 0.55)) * vec2(1.25, 1.0)) * 1.25);
    for (var k = 0; k < 2; k++) {
        let g = p * (24.0 + f32(k) * 19.0) + f32(k) * 7.7;
        let cell = floor(g);
        let own = hash22(cell + f32(k) * 31.0);
        let cycle = time * (0.10 + own.x * 0.09) + own.y * 13.0;
        let turn = hash22(cell + floor(cycle) * 3.1 + 11.0);
        let f = fract(cycle);
        if hash21(cell * 1.7 + floor(cycle)) > beads * middle * middle * middle * 0.022 { continue; }
        let radius = (0.15 + 0.19 * turn.x * turn.x) * smoothstep(0.0, 0.03, f) * (1.0 - f * f);
        let q = (fract(g) - 0.5 - (turn - 0.5) * 0.5) / max(radius, 0.001);
        let l = length(q * vec2(1.0, 0.9 + own.x * 0.2));
        if l < 1.0 { cap = vec4(q, smoothstep(1.0, 0.8, l), radius / (24.0 + f32(k) * 19.0)); }
    }

    for (var i = 0; i < DROPS; i++) {
        let d = lens.drops[i];
        let t = lens.tails[i];
        let r = d.z;
        if r <= 0.0 { continue; }
        if p.y > d.y + r * 1.6 || p.y < min(t.x, d.y) - r * 1.8 { continue; }
        let path = d.x + t.w * p.y + wander(p.y, t.y);
        let head = vec2(d.x + t.w * d.y + wander(d.y, t.y), d.y);
        if abs(p.x - path) > r * 2.5 && abs(p.x - head.x) > r * 2.5 { continue; }
        // Trail: the film of water left behind, and the beads into which it breaks up
        if d.w > 0.02 && p.y < d.y && p.y > t.x {
            let along = (p.y - t.x) / max(d.y - t.x, 0.001);
            let half = r * (0.32 + 0.38 * along);
            let u = (p.x - path) / half;
            if abs(u) < 1.0 {
                let film = (1.0 - u * u) * smoothstep(0.0, 0.25, along) * d.w;
                // The film bends the view on its two edges and shines a little on one of them
                slide.x += u * (1.0 - u * u) * film * r * 1.1;
                slide.y -= film * r * 0.35;
                sheen += film * smoothstep(0.35, 0.95, -u) * 0.16;
                wiped = max(wiped, film);
            }
            let step = r * 1.9;
            let row = floor(p.y / step);
            let h = hash22(vec2(row, t.y * 917.0));
            if h.x < 0.45 && r > 0.008 {
                let at = (row + 0.3 + h.y * 0.4) * step;
                let radius = r * (0.26 + 0.18 * h.y) * smoothstep(0.0, 0.3, along) * d.w;
                let q = (p - vec2(d.x + t.w * at + wander(at, t.y) + (h.x - 0.31) * r * 0.5, at)) / max(radius, 0.0001);
                let l = length(q);
                if l < 1.0 { cap = vec4(q, smoothstep(1.0, 0.55, l), radius); }
            }
        }
        // Head: never quite round, drawn out upwards when it runs
        var q = (p - head) / r;
        let a = atan2(q.y, q.x);
        if q.y < 0.0 { q = vec2(q.x * (1.0 + 0.35 * d.w * min(-q.y, 1.0)), q.y * mix(1.0, 0.62, d.w)); }
        let l = length(q) * (1.0 + 0.07 * sin(a * 2.0 + t.y * 50.0) + 0.05 * sin(a * 3.0 + t.y * 90.0));
        let water = smoothstep(0.25, 1.0, t.z);
        if t.z < 1.0 {
            // A flake is a clump of crystals with a ragged outline: its star is only guessed at its heart
            let at = (p - head) / r;
            let ragged = (crust(at * 3.1 + t.y * 71.0) - 0.5) * 0.85 + (crust(at * 7.3 + t.y * 37.0) - 0.5) * 0.40;
            let fluff = smoothstep(0.95, 0.20, length(at) + ragged);
            ice = max(ice, fluff * (0.50 + 0.16 * crystal(at, t.y)) * (1.0 - t.z * t.z));
        }
        if l < 1.0 && water > 0.0 { cap = vec4(q, smoothstep(1.0, 0.68, l) * water, r); }
    }

    // Between the drops the wet glass is slightly blurred; a trail wipes it clean
    let bent = uv + vec2(slide.x / aspect, slide.y);
    var color = rush(bent, crisp(bent));
    let soft = beads * (1.0 - wiped) * (0.35 + 0.65 * middle);
    if soft > 0.02 {
        var sum = color;
        for (var k = 0; k < 8; k++) {
            let a = f32(k) * 0.785 + 0.4;
            let reach = select(0.0028, 0.0014, k % 2 == 0) * soft;
            sum += scene(uv + vec2(cos(a) / aspect, sin(a)) * reach);
        }
        color = mix(color, sum / 9.0, 0.34);
    }
    // The light that comes from above, without the lamps and the sparks that may be there
    var above = vec3(0.0);
    for (var k = 0; k < 5; k++) { above += min(scene(vec2(uv.x + (f32(k) - 2.0) * 0.09, 0.05 + 0.03 * f32(k % 2))), vec3(0.75)) * 0.2; }

    // Curtains of rain
    if lens.state.x > 0.01 {
        var veil = 0.0;
        for (var k = 0; k < 3; k++) {
            let f = f32(k);
            let columns = 58.0 + f * 53.0;
            let x = (p.x + p.y * (0.10 + f * 0.02)) * columns;
            let column = floor(x);
            let h = hash22(vec2(column, f * 17.0));
            let y = p.y * (1.1 + f * 0.7) - time * (3.6 - f * 0.7) + h.x * 9.0;
            let live = step(hash21(vec2(column, floor(y) + f * 5.0)), 0.55 * lens.state.x);
            let fall = smoothstep(0.0, 0.8, fract(y)) * smoothstep(1.0, 0.93, fract(y));
            veil += live * fall * (1.0 - abs(fract(x) - 0.5) * 2.0) * (0.026 - f * 0.006) * (0.4 + h.y * 1.1);
        }
        color = mix(color, above * 1.15 + 0.02, veil * lens.state.x);
    }

    color += above * min(sheen, 0.3);
    if cap.z > 0.0 {
        // A drop is a tiny fish-eye: it shows the whole scene upside down
        let q = cap.xy;
        let l = min(length(q), 1.0);
        let bend = -q * (cap.w + 0.03 + 0.03 * l * l);
        var inside = watery(uv + vec2(bend.x / aspect, bend.y), 0.010);
        // Dark along its upper edge, bright along the lower one
        inside *= 1.0 + smoothstep(0.35, 1.0, l) * (q.y * 0.42 - 0.10);
        let glint = smoothstep(0.24, 0.06, length(q - vec2(-0.34, -0.42))) + 0.35 * smoothstep(0.55, 0.95, l) * smoothstep(0.1, 0.9, q.y);
        inside += above * glint * 0.55;
        // Melted flakes leave thin water, that hardly shows on a white scene
        color = mix(color, inside, cap.z * 0.78 * (1.0 - 0.65 * lens.state.y));
    }
    // Ice scatters the light of everything around: it is always the whitest thing in the picture
    let white = max(max(above.r, above.g), max(above.b, dot(color, vec3(0.33)))) * 1.25 + 0.03;
    // In heavy snow a crust of ice grows from the corners of the glass
    let cold = smoothstep(0.5, 1.0, lens.state.y);
    if cold > 0.0 {
        let q = abs(uv - 0.5) * 2.0;
        let corner = smoothstep(0.70, 1.02, q.x) * smoothstep(0.42, 1.02, q.y);
        if corner > 0.01 {
            // Turned and twisted layers: the grid of the noise never shows
            let r = mat2x2(0.80, 0.60, -0.60, 0.80);
            let twist = p + (vec2(crust(p * 7.0), crust(p * 7.0 + 19.0)) - 0.5) * 0.16;
            let n = crust(twist * 9.0) * 0.5 + crust(r * twist * 21.0) * 0.3 + crust(r * r * twist * 47.0) * 0.2;
            let grown = smoothstep(0.0, 0.42, corner * 0.95 * cold - n + 0.05);
            // Needles of frost: thin crests, finer and finer
            let a = 1.0 - abs(crust(r * twist * 34.0) * 2.0 - 1.0);
            let b = 1.0 - abs(crust(r * r * twist * 71.0) * 2.0 - 1.0);
            let c = 1.0 - abs(crust(r * r * r * twist * 150.0) * 2.0 - 1.0);
            let needles = a * a * a * 0.5 + b * b * b * 0.35 + c * c * 0.25;
            let slope = (vec2(crust(twist * 30.0), crust(twist * 30.0 + 31.0)) - 0.5) * 0.022;
            // Ice blurs what is behind it
            let through = (scene(uv + slope) + scene(uv - slope) + scene(uv + slope.yx * vec2(1.6, -1.6)) + scene(uv - slope.yx * vec2(1.6, -1.6))) * 0.25;
            color = mix(color, mix(through, white * vec3(0.78, 0.90, 1.08), saturate(0.10 + needles * 0.85)), grown * 0.9);
        }
    }
    color = mix(color, white * vec3(0.80, 0.91, 1.07), ice);
    return vec4(develop(color), 1.0);
}
