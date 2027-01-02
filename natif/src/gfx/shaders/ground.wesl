// The land, the embankments, the distant hills and every structure made of a raw material.
// Four layers of the texture arrays, weighted by the vertex colour and interlocked by their relief.

import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import package::gfx::shaders::common::{open_sky, surroundings, Climate, hash22, blooming, meadow_tint, tangent_normal, ripples, soak, glitter, sink, overshadow};

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{VertexOutput, FragmentOutput}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct GroundSettings {
    climate: Climate,
    layers: vec4<u32>,
    /// Repeats per metre of each layer
    scale: vec4<f32>,
    /// x: 1 when the vegetation tint applies, y: how much snow settles, z: ambient dirt streaks, w: light bouncing between the walls of a tunnel (cd/m2)
    options: vec4<f32>,
    /// Tint of the bare rock
    rock: vec4<f32>,
}

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;
@group(3) @binding(100) var albedo_maps: texture_2d_array<f32>;
@group(3) @binding(101) var albedo_sampler: sampler;
@group(3) @binding(102) var surface_maps: texture_2d_array<f32>;
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: GroundSettings;
@group(3) @binding(106) var contact_map: texture_2d<f32>;
@group(3) @binding(107) var contact_sampler: sampler;
@group(3) @binding(108) var bounce_map: texture_3d<f32>;

/// Height of the lakes and of the sea, the same as in the simulation
const WATER: f32 = -2.2;

struct Sampled {
    color: vec4<f32>,
    surface: vec4<f32>,
}

/// Samples a layer twice with random offsets, so that no repetition shows
fn sample_layer(layer: u32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, pick: f32) -> Sampled {
    let k = pick * 8.0;
    let a = floor(k);
    let f = smoothstep(0.25, 0.75, fract(k));
    let oa = hash22(vec2(a, 3.7));
    let ob = hash22(vec2(a + 1.0, 3.7));
    let ca = textureSampleGrad(albedo_maps, albedo_sampler, uv + oa, layer, dx, dy);
    let cb = textureSampleGrad(albedo_maps, albedo_sampler, uv + ob, layer, dx, dy);
    let w = smoothstep(0.2, 0.8, f - 0.35 * (ca.a - cb.a));
    var out: Sampled;
    out.color = mix(ca, cb, w);
    out.surface = mix(
        textureSampleGrad(surface_maps, albedo_sampler, uv + oa, layer, dx, dy),
        textureSampleGrad(surface_maps, albedo_sampler, uv + ob, layer, dx, dy),
        w,
    );
    return out;
}

fn hash33(p: vec3<f32>) -> vec3<f32> {
    var q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}

struct Chip {
    /// Three numbers that belong to the block
    own: vec3<f32>,
    /// Distance to the next block, in sizes of a block
    edge: f32,
}

/// The block of broken stone that holds a point
fn chisel(p: vec3<f32>) -> Chip {
    let base = floor(p - 0.5);
    var first = 9.0;
    var second = 9.0;
    var out: Chip;
    for (var k = 0u; k < 8u; k++) {
        let c = base + vec3(f32(k & 1u), f32((k >> 1u) & 1u), f32(k >> 2u));
        let h = hash33(c);
        let to = abs(c + 0.5 + (h - 0.5) * 0.62 - p);
        let d = length(to) * 0.22 + max(to.x, max(to.y, to.z)) * 0.78;
        if d < first {
            second = first;
            first = d;
            out.own = h;
        } else if d < second {
            second = d;
        }
    }
    out.edge = second - first;
    return out;
}

struct Distant {
    color: vec3<f32>,
    normal: vec3<f32>,
}

/// Height added to the distant relief by what the mesh is too coarse for: spurs, gullies, ledges
fn spurs(q: vec2<f32>, level: f32) -> f32 {
    let a = textureSampleLevel(noise_map, noise_sampler, q / 2100.0, max(level - 1.0, 0.0));
    let w = q + (a.xy - 0.5) * 260.0;
    let b = textureSampleLevel(noise_map, noise_sampler, w / 760.0, level);
    let c = textureSampleLevel(noise_map, noise_sampler, w / 270.0, level + 1.0);
    let ridge = 1.0 - abs(b.x * 2.0 - 1.0) * 1.8;
    let small = 1.0 - abs(c.y * 2.0 - 1.0) * 1.8;
    return ridge * 62.0 + small * (0.4 + 0.6 * saturate(ridge)) * 26.0;
}

/// The mountains as they show from kilometres away: forest, pastures, bare rock, snow that stays in the gullies
fn mountains(p: vec3<f32>, n: vec3<f32>, distance: f32, broad: vec4<f32>) -> Distant {
    let winter = settings.climate.ground.y;
    let level = clamp(log2(distance / 900.0), 0.0, 5.0);
    let step_ = 7.0 + distance * 0.0022;
    let steep = 1.0 - n.y;
    let force = smoothstep(60.0, 420.0, p.y) * smoothstep(0.02, 0.16, steep);
    let h = spurs(p.xz, level);
    let dx = (spurs(p.xz + vec2(step_, 0.0), level) - h) / step_;
    let dz = (spurs(p.xz + vec2(0.0, step_), level) - h) / step_;
    var out: Distant;
    // Snow fills the gullies and rounds the spurs
    out.normal = normalize(n - vec3(dx, 0.0, dz) * mix(0.14, mix(0.33, 0.42, winter), force));
    // The rock shows by the true steepness of the spurs, more than the light does: otherwise all is snow, as crumpled paper
    let slope = 1.0 - normalize(n - vec3(dx, 0.0, dz) * mix(0.14, mix(0.62, 0.42, winter), force)).y;
    let patches = textureSampleLevel(noise_map, noise_sampler, p.xz / 640.0, level);
    let grain = textureSampleLevel(noise_map, noise_sampler, p.xz / 95.0, max(level - 1.0, 0.0));
    let height = p.y + (h - 40.0) * force;

    // Trees by their mass: dark, broken by clearings, thinning towards their upper limit
    let pasture = mix(vec3(0.115, 0.165, 0.040), vec3(0.185, 0.205, 0.065), patches.y);
    // In the south the hills are scrub to the top: green turning grey, little bare stone
    let dry = max(settings.climate.season.y, saturate(settings.options.z - 1.0));
    let scrub = mix(pasture, vec3(0.092, 0.112, 0.052) * (0.7 + 0.6 * grain.z), dry * 0.85);
    let forest = vec3(0.022, 0.042, 0.020) * (0.6 + grain.x * 0.9);
    let limit = 330.0 + (patches.z - 0.5) * 260.0;
    let wooded = smoothstep(0.44, 0.52, patches.x + grain.y * 0.22 - 0.06 + slope * 0.35) * smoothstep(limit + 40.0, limit - 40.0, height);
    var color = mix(scrub, forest, wooded);
    // Alpine grass, brown and thin, then rock where it is steep or high
    color = mix(color, vec3(0.17, 0.155, 0.075), smoothstep(limit - 30.0, limit + 160.0, height) * 0.7);
    let beds = textureSampleLevel(noise_map, noise_sampler, vec2(height / 210.0, (p.x + p.z) / 1900.0), level * 0.6);
    var stone = mix(vec3(0.066, 0.076, 0.096), vec3(0.205, 0.202, 0.204), beds.x * 0.6 + grain.z * 0.4);
    // The real rock, at the scale of a wall: cracks and ledges that the snow follows
    let fine_ = max(log2(distance * 0.0034), 0.0);
    let wall = textureSampleLevel(albedo_maps, albedo_sampler, vec2((p.x + p.z) * 0.72, p.y) / 240.0, 3u, fine_);
    let broad_wall = textureSampleLevel(albedo_maps, albedo_sampler, vec2((p.x - p.z) * 0.72, p.y) / 790.0 + 0.37, 3u, max(fine_ - 1.7, 0.0));
    let crag = wall.a * 0.55 + broad_wall.a * 0.45;
    stone *= mix(0.42, 1.55, smoothstep(0.28, 0.72, crag));
    let bare = smoothstep(0.26 + 0.14 * dry, 0.44 + 0.16 * dry, slope + smoothstep(limit, limit + 420.0, height) * 0.16 + (grain.x - 0.5) * 0.12);
    color = mix(color, stone, bare);
    // Snow: lower on the slopes that turn away from the sun, never on the walls
    let line = height + (patches.y - 0.5) * 210.0 - out.normal.z * 110.0;
    // It melts on the spurs and stays in the gullies
    let hollow = (0.5 - h / 80.0) * force * 0.16 * (1.0 - winter);
    let hold = smoothstep(mix(0.165, 0.52, winter), mix(0.085, 0.41, winter), slope - hollow - smoothstep(660.0, 1250.0, line) * 0.13 + (grain.y - 0.5) * 0.16 + (beds.x - 0.5) * 0.12 + (crag - 0.5) * mix(0.95, 0.60, winter));
    var snow = smoothstep(mix(960.0, 640.0, winter), mix(1380.0, 860.0, winter), line - 900.0 * dry * (1.0 - winter)) * hold;
    // In winter it lies everywhere but on the walls, and powders the woods
    snow = max(snow, winter * smoothstep(0.50, 0.34, slope + (grain.y - 0.5) * 0.18 + (beds.x - 0.5) * 0.12) * mix(1.0, 0.34 + 0.3 * grain.z, wooded));
    color = mix(color, mix(vec3(0.66, 0.70, 0.77), vec3(0.80, 0.84, 0.90), winter), snow);
    // Kilometres of air turn everything towards the blue
    out.color = mix(color, mix(vec3(0.34, 0.47, 0.68), vec3(0.20, 0.32, 0.45), dry), (1.0 - exp(-distance / 3500.0)) * mix(0.85, 0.62, snow));
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let n = normalize(in.world_normal);
    let distance = length(view.world_position - p);
    let mip = exp2(view.mip_bias);

    // Projection: from above, or from the side that faces the surface on steep parts
    // Where two projections meet, the border wanders along a noise like a crack of the stone, with a thin
    // dither on it: drawn at random over a wide band, the dark hollows of one show as dots in the other
    // Under a smoothed normal a steep triangle may pass for flat: seen from above, its picture would run down in streaks
    let facet = normalize(cross(dpdx(p), dpdy(p)));
    let true_ = facet * select(-1.0, 1.0, dot(facet, n) > 0.0);
    let an = abs(normalize(mix(n, true_, smoothstep(0.90, 0.62, dot(n, true_)))));
    let border = textureSample(noise_map, noise_sampler, p.xz / 5.3 + p.y * vec2(0.151, 0.107));
    let scatter = fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715))) + f32(globals.frame_count % 32u) * 0.61803399);
    // The noise only settles close contests: a projection that sees the surface at a slant would draw the stone out in streaks
    let facing = an * vec3(1.0, 0.93, 1.0) + (border.xyz - 0.5) * 0.24 + vec3(scatter - 0.5, 0.0, 0.5 - scatter) * 0.012;
    var uv = p.xz;
    var side = 0u;
    if max(facing.x, facing.z) > facing.y {
        if facing.x > facing.z { uv = p.zy; side = 1u; } else { uv = p.xy; side = 2u; }
    }
    let dx = dpdx(p) * mip;
    let dy = dpdy(p) * mip;
    var gx = dx.xz;
    var gy = dy.xz;
    if side == 1u { gx = dx.zy; gy = dy.zy; }
    if side == 2u { gx = dx.xy; gy = dy.xy; }

    let fine = textureSample(noise_map, noise_sampler, p.xz / 37.0);
    let broad = textureSample(noise_map, noise_sampler, p.xz / 260.0);
    let pick = textureSample(noise_map, noise_sampler, uv / 61.0).x;

    // Edges between grounds are broken up by the noise, then by the relief of each layer
    // Colours that do not add up to one: the light lost at the bottom of a crack
    let open = min(in.color.r + in.color.g + in.color.b + in.color.a, 1.0);
    let raw = in.color / max(in.color.r + in.color.g + in.color.b + in.color.a, 0.001);
    var weights = raw * (0.55 + vec4(fine.x, 1.0 - fine.x, fine.y, fine.z) * 0.9);

    // The blocks a wall of rock is broken into. Each shows another piece of the stone: its beds stop at the joints
    let stony = settings.layers.w == 3u || settings.layers.w == 17u || settings.layers.w == 12u || settings.layers.w == 19u || settings.layers.w == 22u;
    let broken = stony && raw.w > 0.3 && distance < 170.0;
    // The picture of this stone already holds its blocks: they are neither moved nor cut again
    let whole = settings.layers.w == 3u && settings.rock.r > 1.2;
    let stone_at = vec3(p.x * 0.94 + p.y * 0.16, p.y, p.z * 0.96 - p.y * 0.12) + (fine.xyz - 0.5) * 0.4;
    var large: Chip;
    var shift = vec2(0.0);
    if broken {
        large = chisel(stone_at / vec3(1.55, 1.95, 1.55));
        // On a gentle slope the blocks lie under the turf and the scree: their faces would be tiles on a roof
        shift = (large.own.xy - 0.5) * 9.0 * step(n.y, 0.80) * f32(!whole);
    }

    // Relief: the eye goes down between the stones of the layer that shows most
    var lit = 1.0;
    var sunk = 0.0;
    var thick = 0.0;
    if distance < 38.0 {
        var most = 0u;
        for (var k = 1u; k < 4u; k++) { if weights[k] > weights[most] { most = k; } }
        let kind = settings.layers[most];
        thick = 0.05;
        if kind == 3u { thick = 0.17; }
        if kind == 17u || kind == 19u { thick = 0.13; }
        if kind == 22u { thick = 0.20; }
        if kind == 9u { thick = 0.09; }
        if kind == 0u || kind == 1u { thick = 0.04; }
        thick *= smoothstep(38.0, 20.0, distance) * (1.0 - settings.climate.ground.y * 0.6);
        let eye = normalize(view.world_position - p);
        // Along the surface the relief would be drawn out into streaks and full of holes
        thick *= smoothstep(0.06, 0.42, dot(eye, n));
        let sun = settings.climate.sun;
        let s = settings.scale[most];
        // How far the point seen slides along the surface, from the top of the relief to its bottom
        let slide = (eye / max(dot(eye, n), 0.34) - n) * thick;
        let light = (sun.xyz / max(dot(sun.xyz, n), 0.22) - n) * thick;
        var run = slide.xz;
        var slant_ = light.xz;
        if side == 1u { run = slide.zy; slant_ = light.zy; }
        if side == 2u { run = slide.xy; slant_ = light.xy; }
        let k = pick * 8.0;
        let at = (uv + select(vec2(0.0), shift, most == 3u)) * s + hash22(vec2(floor(k) + step(0.5, fract(k)), 3.7));
        sunk = sink(albedo_maps, albedo_sampler, at, kind, gx * s, gy * s, run * s, select(7, 12, distance < 14.0));
        uv -= run * sunk;
        let up = dot(sun.xyz, n);
        if up > 0.05 && sun.w > 0.1 {
            lit = overshadow(albedo_maps, albedo_sampler, at - run * s * sunk, kind, gx * s, gy * s, slant_ * s, sunk);
            lit = mix(1.0, lit, sun.w * (1.0 - settings.climate.wind.w) * smoothstep(0.05, 0.2, up) * smoothstep(38.0, 20.0, distance));
        }
    }
    var layers: array<Sampled, 4>;
    var top = 0.0;
    for (var k = 0u; k < 4u; k++) {
        if weights[k] < 0.02 { weights[k] = 0.0; continue; }
        let s = settings.scale[k];
        let here = uv + select(vec2(0.0), shift, k == 3u);
        layers[k] = sample_layer(settings.layers[k], here * s, gx * s, gy * s, pick);
        // Bare rock: beds of stone on the cliffs, old weathered blocks on what lies flat
        if (settings.layers[k] == 3u || settings.layers[k] == 17u) && side == 0u {
            let flat_ = smoothstep(0.66, 0.8, n.y + (fine.x - 0.5) * 0.16);
            if flat_ > 0.0 {
                let old = sample_layer(12u, uv * s * 1.6, gx * s * 1.6, gy * s * 1.6, pick);
                layers[k].color = mix(layers[k].color, old.color, flat_);
                layers[k].surface = mix(layers[k].surface, old.surface, flat_);
            }
        }
        // Close to a wall the same rock again, four times finer: its picture alone is a blur at that distance
        if k == 3u && side != 0u && distance < 55.0 {
            let q = here * s * 3.9 + 0.31;
            let grain = sample_layer(settings.layers[k], q, gx * s * 3.9, gy * s * 3.9, pick);
            let even = textureSampleLevel(albedo_maps, albedo_sampler, q, settings.layers[k], 7.0).rgb;
            let share = smoothstep(55.0, 18.0, distance);
            let more = clamp(dot(grain.color.rgb, vec3(0.3, 0.6, 0.1)) / max(dot(even, vec3(0.3, 0.6, 0.1)), 0.02), 0.45, 1.55);
            layers[k].color = vec4(layers[k].color.rgb * mix(1.0, more, 0.46 * share), layers[k].color.a);
            layers[k].surface = vec4(layers[k].surface.xy + (grain.surface.xy - 0.5) * 1.05 * share, layers[k].surface.zw);
        }
        // Far away, a larger version of the same material replaces the fine one
        let far = smoothstep(25.0, 120.0, distance) * 0.6;
        if far > 0.01 {
            let coarse = sample_layer(settings.layers[k], uv * s * 0.17, gx * s * 0.17, gy * s * 0.17, pick);
            layers[k].color = mix(layers[k].color, coarse.color, far);
            layers[k].surface = mix(layers[k].surface, coarse.surface, far);
        }
        weights[k] = weights[k] * 1.6 + layers[k].color.a * step(0.02, weights[k]);
        top = max(top, weights[k]);
    }
    var color = vec4(0.0);
    var surface = vec4(0.0);
    var total = 0.0;
    var vegetation = 0.0;
    for (var k = 0u; k < 4u; k++) {
        let w = max(weights[k] - top + 0.22, 0.0) * step(0.001, weights[k]);
        if w <= 0.0 { continue; }
        color += layers[k].color * w;
        surface += layers[k].surface * w;
        total += w;
        if k < 2u { vegetation += w; }
    }
    color /= max(total, 0.0001);
    surface /= max(total, 0.0001);
    vegetation = vegetation / max(total, 0.0001) * settings.options.x;

    // A cliff is broken in blocks: upright joints, dark and narrow, and blocks that do not all have the same tone
    if raw.w > 0.35 && side != 0u && distance < 140.0 {
        let here = uv;
        let joint = textureSampleGrad(noise_map, noise_sampler, here * vec2(0.30, 0.135), gx * vec2(0.30, 0.135), gy * vec2(0.30, 0.135)).x;
        let split = textureSampleGrad(noise_map, noise_sampler, here * vec2(0.80, 0.36) + 0.37, gx * vec2(0.80, 0.36), gy * vec2(0.80, 0.36)).y;
        let tone = textureSampleGrad(noise_map, noise_sampler, here * vec2(0.21, 0.15) + 0.61, gx * 0.21, gy * 0.21).z;
        let wander = (fine.x - 0.5) * 0.06;
        let crack = max(smoothstep(0.022, 0.005, abs(joint - 0.5 + wander)), 0.6 * smoothstep(0.016, 0.004, abs(split - 0.5 + wander)) * smoothstep(60.0, 20.0, distance));
        let much = smoothstep(0.35, 0.75, raw.w) * smoothstep(140.0, 70.0, distance);
        color = vec4(color.rgb * mix(1.0, mix(0.80, 1.16, smoothstep(0.34, 0.66, tone)) * (1.0 - 0.22 * crack), much), color.a);
    }

    // Frost split the stone in blocks with flat faces: each one turns its own way in the light, and dark joints part them
    var hewn = vec3(0.0);
    if broken {
        let much = smoothstep(0.30, 0.70, raw.w) * smoothstep(120.0, 45.0, distance) * smoothstep(0.84, 0.62, n.y) * select(1.0, 0.45, whole);
        let near = smoothstep(46.0, 16.0, distance);
        // Wet, the faces would flash like tiles, each with its piece of sky
        hewn = (large.own - 0.5) * mix(1.15, 0.40, settings.climate.ground.x) * much;
        var dark = 0.48 * smoothstep(0.060, 0.010, large.edge) * smoothstep(0.34, 0.56, fine.w * 0.5 + large.own.y * 0.5);
        var tone = mix(0.86, 1.12, large.own.z);
        if near > 0.0 {
            let small = chisel(stone_at / vec3(0.50, 0.62, 0.50) + 7.3);
            hewn += (small.own - 0.5) * 0.72 * much * near;
            dark = max(dark, 0.30 * near * smoothstep(0.085, 0.015, small.edge));
            tone *= mix(1.0, mix(0.90, 1.09, small.own.y), near);
        }
        color = vec4(color.rgb * mix(1.0, tone * (1.0 - dark), much), color.a);
        surface.a *= 1.0 - dark * 0.7 * much;
    }

    // Under the trees: dead leaves, moss, twigs. Its share is what the colours have beyond one.
    let autumn = settings.climate.season.x;
    // In autumn the wind carries the leaves over the meadows too
    let blown = 0.42 * autumn * saturate(raw.x + raw.y) * smoothstep(150.0, 60.0, distance);
    let shade = saturate(in.color.r + in.color.g + in.color.b + in.color.a - 1.0 + blown) * settings.options.x * (1.0 - settings.options.z);
    if shade > 0.02 {
        let dead = select(14u, 20u, autumn > 0.5);
        let s = sample_layer(dead, uv * 0.5, gx * 0.5, gy * 0.5, pick);
        let far = sample_layer(dead, uv * 0.13, gx * 0.13, gy * 0.13, pick);
        let k = smoothstep(20.0, 90.0, distance) * 0.6;
        let litter = smoothstep(0.30, 0.62, shade * 1.05 + (fine.x - 0.5) * 0.7 + (s.color.a - color.a) * 0.35);
        // Moss gathers in cushions
        let moss = smoothstep(0.52, 0.72, fine.y + (s.color.a - 0.5) * 0.3) * 0.65 * (1.0 - autumn * 0.8);
        let mixed = mix(s.color.rgb, far.color.rgb, k);
        // Beyond a few metres the leaves are a carpet of warm tones, not a million sparks
        let carpet = textureSampleLevel(albedo_maps, albedo_sampler, uv * 0.13, dead, 5.5).rgb;
        let leaves = mix(mixed, carpet, 0.58 * autumn * smoothstep(7.0, 32.0, distance)) * mix(vec3(0.92, 0.94, 0.80), vec3(1.04, 0.96, 0.84), autumn);
        let damp = mix(leaves, dot(leaves, vec3(0.3, 0.6, 0.1)) * vec3(0.62, 1.02, 0.20), moss);
        color = mix(color, vec4(damp, s.color.a), litter);
        surface = mix(surface, mix(s.surface, far.surface, k), litter);
        vegetation *= 1.0 - litter;
    }

    var albedo = color.rgb * mix(vec3(0.86 + broad.z * 0.28), meadow_tint(fine, broad, settings.climate.season), vegetation);
    // Beyond the reach of the blades the flowers are specks, then a blush on the meadow
    if vegetation > 0.05 && settings.climate.ground.y < 0.5 {
        let bloom = blooming(textureSample(noise_map, noise_sampler, p.xz / 83.0 + 0.19), settings.climate.season);
        let speck = textureSample(noise_map, noise_sampler, p.xz / 2.9);
        let dots_ = mix(smoothstep(0.60, 0.70, speck.x * 0.6 + speck.z * 0.4), 0.60 * smoothstep(0.42, 0.62, textureSample(noise_map, noise_sampler, p.xz / 14.0).y), smoothstep(40.0, 130.0, distance));
        albedo = mix(albedo, bloom.rgb * 0.9, dots_ * bloom.w * 0.78 * vegetation * smoothstep(12.0, 34.0, distance) * (1.0 - smoothstep(500.0, 1100.0, distance)));
    }
    var rough = surface.b;
    var ao = surface.a;
    // Beyond the blades a meadow is not a carpet: tussocks that catch the light on one side, darker scrub in the folds
    var hummock = vec2(0.0);
    let rolling = vegetation * smoothstep(9.0, 34.0, distance) * (1.0 - smoothstep(420.0, 900.0, distance)) * (1.0 - settings.climate.ground.y);
    if rolling > 0.02 {
        let small = 1.0 - smoothstep(60.0, 170.0, distance);
        let here = textureSample(noise_map, noise_sampler, p.xz / 8.7);
        let there = textureSample(noise_map, noise_sampler, p.xz / 8.7 + vec2(0.021, 0.0));
        let yonder = textureSample(noise_map, noise_sampler, p.xz / 8.7 + vec2(0.0, 0.021));
        let blades = textureSample(noise_map, noise_sampler, p.xz / vec2(1.7, 1.9) + 0.4);
        let high = here.x * 0.55 + here.w * 0.45;
        let tuft = smoothstep(0.34, 0.64, mix(high, blades.y, 0.45 * small));
        albedo *= mix(vec3(1.0), mix(vec3(0.70, 0.76, 0.72), vec3(1.14, 1.12, 1.04), tuft), rolling);
        let scrub = smoothstep(0.60, 0.68, textureSample(noise_map, noise_sampler, p.xz / 34.0 + 0.7).z * 0.6 + here.y * 0.4);
        albedo = mix(albedo, vec3(0.050, 0.078, 0.026) * (0.55 + 0.9 * blades.x), scrub * 0.50 * rolling * smoothstep(26.0, 60.0, distance));
        ao *= mix(1.0, 0.60 + 0.40 * tuft, rolling);
        hummock = vec2(high - there.x * 0.55 - there.w * 0.45, high - yonder.x * 0.55 - yonder.w * 0.45) * 1.3 * rolling;
    }
    if (settings.layers.w == 3u || settings.layers.w == 17u) && !whole && raw.w > 0.02 {
        // Rock is not one grey: warm beds, cold beds, dark streaks where the water runs, lichen
        let beds = textureSample(noise_map, noise_sampler, vec2((p.y + fine.x * 6.0) / 23.0, (p.x + p.z) / 190.0));
        let runs = textureSample(noise_map, noise_sampler, vec2((p.x - p.z) / 11.0, p.y / 120.0));
        var tint = mix(vec3(0.95, 0.98, 1.03), vec3(1.15, 1.06, 0.92), smoothstep(0.35, 0.7, beds.x));
        tint *= mix(0.86, 1.16, beds.y);
        tint *= 1.0 - 0.15 * smoothstep(0.56, 0.78, runs.z) * smoothstep(0.85, 0.5, n.y);
        // Cracks are deep and dark, and a pale stone never burns white in the sun
        tint *= mix(0.60, 1.10, smoothstep(0.18, 0.56, color.a));
        // Close by, the grain of the stone itself
        let close_ = smoothstep(24.0, 8.0, distance);
        if close_ > 0.0 {
            let s = settings.scale.w * 4.3;
            let grit = textureSampleGrad(albedo_maps, albedo_sampler, uv * s + 0.37, 12u, gx * s, gy * s).a;
            tint *= mix(1.0, mix(0.66, 1.20, smoothstep(0.25, 0.70, grit)), close_ * 0.85);
        }
        // The ochre of its picture stays as a stain here and there, on a stone that is grey
        let stain = mix(0.28, 0.70, smoothstep(0.50, 0.68, beds.z * 0.6 + fine.y * 0.4));
        albedo = mix(albedo, mix(vec3(dot(albedo, vec3(0.3, 0.6, 0.1))) * vec3(1.03, 1.0, 0.94), albedo, stain), saturate(raw.w * 1.3));
        albedo = mix(albedo, mix(vec3(dot(albedo, vec3(0.30, 0.59, 0.11))), albedo, settings.rock.w), raw.w);
        albedo *= mix(vec3(1.0), tint * settings.rock.rgb, raw.w);
        let pale = dot(albedo, vec3(0.3, 0.6, 0.1));
        albedo /= 1.0 + max(pale - 0.26, 0.0) * 2.2 * raw.w;
    }
    // The same stone by the sea: bleached by the sun and the salt, its rust faded, its cracks still dark
    if whole {
        let grey = dot(albedo, vec3(0.30, 0.59, 0.11));
        var bleached = mix(vec3(grey), albedo, settings.rock.w) * settings.rock.rgb;
        // Full sun must leave it its grain: pale, never white
        bleached *= 0.74;
        bleached /= 1.0 + max(dot(bleached, vec3(0.3, 0.6, 0.1)) - 0.25, 0.0) * 1.9;
        // Its cracks go deep, and each block has its own age
        bleached *= mix(0.26, 1.10, smoothstep(0.18, 0.58, color.a)) * mix(0.84, 1.10, smoothstep(0.30, 0.70, broad.x));
        albedo = mix(albedo, bleached, raw.w);
    }
    // The bank of a lake: dark soaked mud at the edge of the water, then a ragged beach of silt where the grass gives up
    let above = p.y - WATER + (fine.x - 0.5) * 0.55 + (color.a - 0.5) * 0.30;
    let bank = smoothstep(1.05, 0.35, above) * settings.options.x * (1.0 - raw.w) * smoothstep(400.0, 200.0, distance);
    let silt = mix(vec3(0.135, 0.105, 0.062), vec3(0.235, 0.195, 0.125), smoothstep(0.25, 0.95, above)) * (0.55 + color.a * 0.9);
    albedo = mix(albedo, silt, bank * 0.8);
    vegetation *= 1.0 - bank * 0.8;
    let lapped = smoothstep(0.42, 0.10, above) * settings.options.x;
    albedo *= 1.0 - 0.52 * lapped;
    rough = mix(rough, 0.24, lapped * 0.8);
    var tn = tangent_normal(surface);
    // The grain of the rock is finer than its picture tells: close by, too much relief would turn it to wax
    tn = normalize(vec3(tn.xy * (1.0 - 0.25 * saturate(raw.w)), tn.z));
    tn = normalize(vec3(tn.xy * mix(1.0, 0.45, smoothstep(30.0, 160.0, distance)), tn.z));

    tn = normalize(vec3(tn.xy + hummock, tn.z));
    let carved = smoothstep(0.004, 0.03, thick);
    albedo *= mix(1.0, mix(1.08, 0.55, smoothstep(0.3, 0.9, sunk)) * mix(0.45, 1.0, lit), carved * (1.0 - vegetation * 0.5));
    tn = normalize(vec3(tn.xy * (1.0 + 0.3 * carved), tn.z));

    // Rain: soaked ground, then standing water in the hollows of flat parts
    let climate = settings.climate;
    let wet = climate.ground.x;
    let porosity = mix(0.95, 0.55, vegetation);
    let hollow = smoothstep(0.62, 0.3, color.a + (1.0 - fine.y) * 0.35);
    let pool = climate.ground.z * hollow * smoothstep(0.985, 0.998, n.y) * (1.0 - vegetation * 0.7);
    albedo = soak(albedo, wet, porosity);
    rough = mix(rough, rough * mix(0.62, 0.8, vegetation), wet);
    rough = mix(rough, 0.06, pool);
    var rings = vec2(0.0);
    if climate.ground.w > 0.01 && pool > 0.05 && distance < 40.0 {
        rings = ripples(p.xz * 2.2, globals.time) * climate.ground.w * 0.25;
    }
    tn = normalize(mix(tn, vec3(rings, 1.0), pool));

    var bend = vec3(0.0);
    albedo *= mix(0.42, 1.0, open);
    ao *= open;
    // Snow settles on what faces the sky, first in the hollows
    let settle = climate.ground.y * settings.options.y * (1.0 - in.color.g * step(1.0, settings.options.w));
    var snow = 0.0;
    var crystal = vec4(n, 0.0);
    if settle > 0.001 {
        // Bare stone in the cold: dark and grey, it sets off the white of its ledges
        albedo = mix(albedo, mix(vec3(dot(albedo, vec3(0.3, 0.6, 0.1))), albedo, 0.42) * vec3(0.80, 0.84, 0.92), raw.w * settle);
        // Grass on the slopes too steep to hold snow is dry and pale with frost
        let straw = dot(albedo, vec3(0.3, 0.6, 0.1)) * vec3(1.22, 1.10, 0.92) + vec3(0.05, 0.06, 0.075);
        albedo = mix(albedo, straw, vegetation * settle * 0.85);
        let gusts = textureSample(noise_map, noise_sampler, p.xz / 13.0);
        let grit = textureSample(noise_map, noise_sampler, vec2(p.x + p.y * 0.4, p.z - p.y * 0.3) / 2.6);
        // From afar the same stone would repeat its edge all over the slope: there the snow follows the beds of the rock
        let beds_ = textureSample(noise_map, noise_sampler, vec2((p.x + p.z * 0.62) / 23.0 + (fine.y - 0.5) * 0.7, p.y / 5.5 + (gusts.x - 0.5) * 0.5));
        let raised = mix(color.a, saturate(beds_.x * 0.62 + gusts.z * 0.38), smoothstep(18.0, 60.0, distance) * (1.0 - raw.w * smoothstep(110.0, 50.0, distance)));
        let holds = smoothstep(mix(0.72, 0.50, settle), mix(0.95, 0.74, settle), n.y + (raised - 0.5) * 0.22 + (gusts.x - 0.5) * 0.18 + raw.w * ((grit.x + grit.z * 0.5 - 0.75) * 0.55 + (fine.y - 0.5) * 0.3 + hewn.y * 0.18 - 0.13 + (grit.x - 0.5) * 0.55 + min(n.y - 0.66, 0.0) * 1.4) + (1.0 - raw.w) * 0.24);
        snow = smoothstep(0.0, 0.25, settle * 1.7 - (1.0 - holds) * 1.7 - (raised * 0.35 + fine.x * 0.25) * (1.3 - settle));
        let s = sample_layer(7u, p.xz * 0.36, dx.xz * 0.36, dy.xz * 0.36, pick);
        // Waves left by the wind
        crystal = glitter(p, normalize(n + vec3(gusts.x - 0.5, 0.0, gusts.y - 0.5) * 0.35), distance);
        crystal.w *= snow;
        // Long drifts first, then the low ridges the wind has combed across them
        let drifts = textureSample(noise_map, noise_sampler, (p.xz * mat2x2(0.76, -0.64, 0.64, 0.76)) / vec2(9.5, 3.4) + 0.19);
        bend = (vec3(gusts.x - 0.5, 0.0, gusts.y - 0.5) * 0.85 + vec3(drifts.x - 0.5, 0.0, drifts.y - 0.5) * 0.72 * smoothstep(90.0, 30.0, distance)) * snow * smoothstep(0.6, 0.9, n.y);
        albedo = mix(albedo, s.color.rgb * mix(vec3(0.43, 0.56, 0.82), vec3(0.93), smoothstep(0.30, 0.64, gusts.x * 0.5 + drifts.x * 0.35 + fine.y * 0.15)), snow);
        rough = mix(rough, s.surface.b, snow);
        ao = mix(ao, s.surface.a, snow);
        tn = normalize(mix(tn, tangent_normal(s.surface), snow));
    }

    if settings.options.z > 0.5 {
        let far = mountains(p, n, distance, broad);
        let island = saturate(settings.options.z - 1.0);
        let blend = smoothstep(mix(350.0, 90.0, island), mix(1100.0, 520.0, island), distance);
        albedo = mix(albedo, far.color, blend);
        bend = mix(bend, far.normal - n, blend);
        ao = mix(ao, 1.0, blend);
        rough = mix(rough, 0.95, blend);
        tn = normalize(mix(tn, vec3(0.0, 0.0, 1.0), blend));
    }

    // Tangent frames of the three projections
    let m = normalize(n + bend);
    var world_n = m;
    if side == 0u {
        world_n = normalize(vec3(m.x + tn.x, m.y * tn.z, m.z + tn.y));
    } else if side == 1u {
        world_n = normalize(vec3(m.x * tn.z, m.y + tn.y, m.z + tn.x));
    } else {
        world_n = normalize(vec3(m.x + tn.x, m.y + tn.y, m.z * tn.z));
    }

    world_n = normalize(world_n + hewn * (1.0 - snow));
    world_n = normalize(mix(world_n, crystal.xyz, crystal.w));
    rough = mix(rough, 0.16, crystal.w);

    // Close to what stands on it the ground is dark. Steep faces read it a little before them: their foot only
    let closed = open_sky(contact_map, contact_sampler, p.xz + n.xz * 0.35, settings.climate.season.z);
    // (the golden floor of a field lies among its own stalks: they are not its walls. Nor is a cliff in its own shade:
    // the map tells what stands on the land, and its ledges are high above it)
    let shelter = mix(1.0, closed, step(0.25, settings.options.y) * smoothstep(0.35, 0.80, n.y) * (1.0 - smoothstep(60.0, 130.0, distance)) * (1.0 - step(0.25, settings.options.w) * step(settings.options.w, 0.75)));
    // On open turf the shade of a hill still takes the light of half the sky
    let turf = vegetation * smoothstep(6.0, 20.0, distance);
    albedo *= mix(mix(0.58, 0.86, turf), 1.0, smoothstep(0.25, 1.0, shelter));
    ao *= mix(shelter, 1.0, 0.55 * turf);
    pbr_input.material.base_color = vec4(albedo, 1.0);
    pbr_input.material.perceptual_roughness = clamp(rough, 0.05, 1.0);
    pbr_input.material.metallic = 0.0;
    // Leaves and wet pores hide the grazing highlights that a flat plane would show
    pbr_input.material.reflectance = vec3(mix(mix(0.4, 0.18, vegetation), 0.5, max(pool, snow * 0.3)));
    // Deep in a tunnel (second weight of the concrete) the lamps and the walls replace the sky
    let deep = in.color.g * step(1.0, settings.options.w);
    // The sunlit rock and walls around light this place too; between them the sky is narrow
    let around = surroundings(bounce_map, contact_sampler, p, n, settings.climate.season.z);
    pbr_input.diffuse_occlusion = vec3(ao * (1.0 - deep) * mix(mix(0.42, 0.74, turf), 1.0, around.sky));
    pbr_input.specular_occlusion = 1.0 - deep;
    // The packed surface has no room for the line above: without this the sky would shine in the tunnel
    pbr_input.material.reflectance *= 1.0 - deep;
    pbr_input.material.emissive = vec4(albedo * ao * vec3(0.88, 0.90, 0.88) * settings.options.w * deep * view.exposure, 0.0);
    pbr_input.material.emissive += vec4(albedo * ao * around.light * 0.3183 * settings.climate.sun.w * (1.0 - deep) * view.exposure, 0.0);
    // The shade of a hill on a meadow is green and clear, never a black hole
    pbr_input.material.emissive += vec4(albedo * vec3(0.92, 1.0, 0.90) * 1500.0 * turf * settings.climate.sun.w * (1.0 - settings.climate.wind.w) * (1.0 - snow) * view.exposure, 0.0);
    pbr_input.N = world_n;

@if(PREPASS_PIPELINE) {
    // The bottom of the relief passes more slowly than its surface: the next frame must look for it where it really is
    var moved = in;
    let below = normalize(view.world_position - p) * (sunk * thick / max(dot(normalize(view.world_position - p), n), 0.20));
    moved.world_position = vec4(in.world_position.xyz - below, 1.0);
    @if(MOTION_VECTOR_PREPASS)
    moved.previous_world_position = vec4(in.previous_world_position.xyz - below, 1.0);
    return deferred_output(moved, pbr_input);
}
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
