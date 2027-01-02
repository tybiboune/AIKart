// The road: asphalt, worn paint, kerbs, rubber, repairs and puddles.
// uv.x: 0 (right edge) to 1 (left edge); uv.y: metres from the start line.
// colour.r: under cover (tunnel), colour.g: curvature of the bend (signed, 0.5 = straight), colour.a: how dry a tunnel keeps it

import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import package::gfx::shaders::common::{open_sky, surroundings, Climate, hash21, hash22, tangent_normal, ripples, soak, glint, glitter, storm_place, storm_sky};

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{VertexOutput, FragmentOutput}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct RoadSettings {
    climate: Climate,
    /// x: width, y: length, z: 1 for an arena, w: share of the width taken by a kerb
    shape: vec4<f32>,
    /// rgb: light bouncing between the walls of a tunnel (cd/m2)
    bounce: vec4<f32>,
    /// Two for each lamp: place and radius, then intensity (cd)
    glints: array<vec4<f32>, 128>,
}

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;
@group(3) @binding(100) var albedo_maps: texture_2d_array<f32>;
@group(3) @binding(101) var albedo_sampler: sampler;
@group(3) @binding(102) var surface_maps: texture_2d_array<f32>;
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: RoadSettings;
@group(3) @binding(106) var puddle_map: texture_2d<f32>;
@group(3) @binding(107) var puddle_sampler: sampler;
@group(3) @binding(108) var contact_map: texture_2d<f32>;
@group(3) @binding(109) var contact_sampler: sampler;
@group(3) @binding(110) var bounce_map: texture_3d<f32>;

/// Antialiased band: 1 inside [a, b]
fn band(x: f32, a: f32, b: f32, w: f32) -> f32 {
    return smoothstep(a - w, a + w, x) * (1.0 - smoothstep(b - w, b + w, x));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let n = normalize(in.world_normal);
    let width = settings.shape.x;
    let len = settings.shape.y;
    let arena = settings.shape.z;
    let across = (in.uv.x - 0.5) * width;   // metres left of the centre line
    let along = in.uv.y;
    let distance = length(view.world_position - p);
    let wx = max(fwidth(across), 0.002) * 0.75;
    let wy = max(fwidth(along), 0.002) * 0.75;

    let fine = textureSample(noise_map, noise_sampler, p.xz / 9.0);
    let broad = textureSample(noise_map, noise_sampler, p.xz / 71.0);
    let grain = textureSample(noise_map, noise_sampler, p.xz / 1.7);

    let suv = p.xz * 0.5;
    var asphalt = textureSample(albedo_maps, albedo_sampler, suv, 4u);
    var surface = textureSample(surface_maps, albedo_sampler, suv, 4u);
    // Bitumen is a neutral grey, barely warm: the sun already gilds it, and the sky cools its shade
    var color = asphalt.rgb * mix(vec3(1.68, 1.70, 1.70), vec3(1.7, 1.74, 1.78), in.color.b) * (0.86 + broad.x * 0.3);
    // Dry and by day the bitumen is a warm dark grey: what the sun and the shade of the trees draw on it stands out
    color *= mix(1.0, 0.93, (1.0 - settings.climate.wind.w) * (1.0 - settings.climate.ground.x)) * mix(vec3(1.0), vec3(1.03, 0.97, 0.93), settings.climate.sun.w);
    var rough = surface.b;
    // Stones smaller than a pixel sparkle: afar the bitumen is one even matter
    let blend = smoothstep(9.0, 34.0, distance);
    let even = textureSampleLevel(albedo_maps, albedo_sampler, suv, 4u, 6.0).rgb;
    color *= mix(vec3(1.0), even / max(asphalt.rgb, vec3(0.02)), blend * 0.7);
    var ao = surface.a;
    var tn = tangent_normal(surface);
    var relief = asphalt.a;
    // The aggregate stands out of the bitumen, close by
    let coarse = smoothstep(26.0, 6.0, length(view.world_position - p));
    color *= mix(1.0, mix(0.90, 1.04, smoothstep(0.30, 0.72, relief)), coarse);
    // Pale stones next to black holes read as salt and pepper: their tones are drawn together
    color = mix(color, color * even / max(asphalt.rgb, vec3(0.02)), 0.34 * (1.0 - blend));
    tn = normalize(vec3(tn.xy * (1.0 - 0.10 * coarse), tn.z));

    // Repairs: rectangles of fresher asphalt with a sealed joint
    let patch_cell = vec2(floor(along / 13.0), floor(in.uv.x * 2.0));
    let ph = hash22(patch_cell + 5.3);
    if ph.x > 0.72 && arena < 0.5 {
        let size = vec2(2.2 + ph.y * 4.0, 1.1 + ph.y * 0.8);
        let local = abs(vec2(along - (patch_cell.x + 0.5) * 13.0, across - (patch_cell.y - 0.5) * width * 0.5)) - size * 0.5;
        // Rounded corners and edges eaten by the traffic; the tone fades with age
        let gnawed = (fine.y - 0.5) * 0.42 + (grain.x - 0.5) * 0.16;
        let d = length(max(local + 0.35, vec2(0.0))) + min(max(local.x, local.y) + 0.35, 0.0) - 0.35 + gnawed;
        // Some are recent and dark, others have turned paler than the road
        let age = mix(0.72, 1.16, hash21(patch_cell + 1.7));
        color = mix(color, color * age, smoothstep(0.10, -0.10, d));
        color *= 1.0 - smoothstep(0.05, 0.01, abs(d)) * 0.20 * smoothstep(0.35, 0.6, grain.y);
    }
    // Cracks, sealed with bitumen here and there
    // They follow the road, as the joints and the wheels open them: never a loop
    let split = textureSample(noise_map, noise_sampler, vec2(across / 46.0 + 0.13, along / 210.0)).y;
    let crack_line = abs(split - 0.5 + (fine.x - 0.5) * 0.022 + (broad.y - 0.5) * 0.03);
    let crack = smoothstep(0.0011, 0.0004, crack_line) * smoothstep(0.52, 0.64, broad.z);
    color *= 1.0 - crack * 0.34;
    ao *= 1.0 - crack * 0.4;
    // Older cracks were sealed with tar: black, smooth, wandering ribbons
    let seal = smoothstep(0.0050, 0.0034, crack_line) * smoothstep(0.50, 0.40, broad.z) * (1.0 - in.color.r);
    color = mix(color, vec3(0.016, 0.016, 0.018), seal * 0.42);
    rough = mix(rough, 0.62, seal * 0.8);
    // Years of sun and wheels: the bitumen greys in broad stains
    color *= mix(0.74, 1.30, smoothstep(0.30, 0.70, broad.x * 0.65 + fine.y * 0.35));

    // Rubber laid along the racing line: it cuts the bends on the inside
    let bend = in.color.g * 2.0 - 1.0;
    let line_at = bend * width * 0.27;
    let lane = across - line_at;
    let tracks = exp(-pow((abs(lane) - 0.86) / 0.3, 2.0)) * 0.55 + exp(-pow(lane / 1.7, 2.0)) * 0.45;
    let rubber = tracks * (0.5 + abs(bend) * 0.7) * (0.75 + fine.z * 0.5);
    color = mix(color, vec3(0.034, 0.031, 0.028), clamp(rubber * 0.84, 0.0, 0.82));
    // Years of wheels have combed the surface: long pale and dark threads that run with the road
    let thread = textureSample(noise_map, noise_sampler, vec2(across * 0.92, along * 0.021));
    let strand = textureSample(noise_map, noise_sampler, vec2(across * 0.27 + 0.4, along * 0.008));
    color *= 1.0 + ((thread.x - 0.5) * 0.62 + (strand.y - 0.5) * 0.70) * (1.0 - in.color.r * 0.5);
    rough = mix(rough, 0.6, clamp(rubber, 0.0, 1.0) * 0.6);

    // Someone braked too late here: two black streaks that drift and fade
    let braking = floor(along / 34.0);
    let odds = hash22(vec2(braking, 7.7));
    let into = (fract(along / 34.0) * 34.0 - odds.x * 9.0) / (9.0 + odds.y * 14.0);
    if odds.x > 0.30 && into > 0.0 && into < 1.0 && in.color.r < 0.5 {
        let start_ = (odds.y - 0.5) * width * 0.55 + (odds.x - 0.65) * width * 0.75 * into * into;
        let streak = smoothstep(0.17, 0.09, abs(abs(across - start_) - 0.74));
        let laid = streak * smoothstep(0.0, 0.25, into) * smoothstep(1.0, 0.72, into) * (0.55 + 0.45 * relief) * smoothstep(0.2, 0.5, fine.x + 0.15);
        color = mix(color, vec3(0.017, 0.016, 0.015), laid * 0.72);
        rough = mix(rough, 0.52, laid * 0.6);
    }

    // Dust and gravel swept to the sides
    let edge = width * 0.5 - abs(across);
    let dust = smoothstep(1.5, 0.3, edge) * smoothstep(0.35, 0.75, fine.y) * (1.0 - in.color.r);
    color = mix(color, vec3(0.21, 0.17, 0.115), dust * 0.42);

    // ---- Paint ----
    let kerb = settings.shape.w * width;
    let wear = smoothstep(0.28, 0.6, relief * 0.55 + fine.x * 0.35 + grain.z * 0.25 - rubber * 0.18);
    var paint = 0.0;
    // Edge lines, just inside the kerbs
    paint = max(paint, band(edge, kerb + 0.10, kerb + 0.24, wx));
    if arena < 0.5 {
        // Dashed centre line
        let dash = band(fract(along / 7.0) * 7.0, 0.0, 3.0, wy);
        paint = max(paint, band(abs(across), -1.0, 0.065, wx) * dash);
        // Grid: brackets behind the start line, staggered left and right
        let back = len - along;
        if back < 40.0 {
            for (var row = 0; row < 8; row++) {
                let s = select(-1.0, 1.0, row % 2 == 0);
                let y = back - 5.0 - f32(row) * 4.0;
                let x = across - s * 1.8;
                let front = band(y, -0.08, 0.08, wy) * band(abs(x), -1.0, 1.05, wx);
                let sides = band(abs(x), 0.95, 1.05, wx) * band(y, -0.08, 1.1, wy);
                paint = max(paint, max(front, sides));
            }
        }
    }
    let paint_color = vec3(0.74, 0.74, 0.70);
    color = mix(color, paint_color * (0.8 + grain.x * 0.3), paint * wear * 0.94);
    rough = mix(rough, 0.5, paint * wear);
    tn = normalize(vec3(tn.xy * (1.0 - paint * wear * 0.6), tn.z));

    // Start line: two rows of chequers across the road
    let start = min(along, len - along);
    if start < 1.4 {
        let c = vec2(floor((across + 100.0) / 0.5), floor((along + select(0.0, 100.0 - len, along > len * 0.5) + 100.0) / 0.5));
        let check = (c.x + c.y) - 2.0 * floor((c.x + c.y) * 0.5);
        let on = band(start, -1.0, 1.0, wy) * step(kerb, edge);
        color = mix(color, mix(vec3(0.02), vec3(0.8), check), on * mix(wear, 1.0, 0.5));
        rough = mix(rough, 0.45, on);
    }

    // Kerbs: red and white blocks of concrete, scuffed by the tyres
    let on_kerb = smoothstep(kerb + wx, kerb - wx, edge) * (1.0 - in.color.r * 0.0);
    if on_kerb > 0.0 {
        let block = along / 1.6;
        let which = smoothstep(-0.02, 0.02, sin(block * 3.14159265)) ;
        let joint = smoothstep(0.03, 0.01, abs(fract(block + 0.5) - 0.5) * 1.6);
        var k = mix(vec3(0.47, 0.026, 0.020), vec3(0.62, 0.59, 0.54), which);
        let scuff = smoothstep(0.45, 0.8, fine.z * 0.6 + grain.y * 0.5);
        k = mix(k, vec3(0.05), scuff * 0.46) * (0.74 + grain.x * 0.28 + (broad.y - 0.5) * 0.5);
        k *= 1.0 - joint * 0.55;
        color = mix(color, k, on_kerb);
        rough = mix(rough, 0.52 + scuff * 0.2, on_kerb);
        ao = mix(ao, 1.0 - joint * 0.4, on_kerb);
        // Ribs across the kerb
        let rib = cos(along * 6.2831853 / 0.4);
        tn = normalize(mix(tn, vec3(grain.x * 0.08 - 0.04, 0.0, 1.0), on_kerb));
        tn = normalize(tn + vec3(0.0, rib * 0.10 * on_kerb * smoothstep(60.0, 20.0, distance), 0.0));
    }

    // ---- Water ----
    let cover = in.color.r;
    let climate = settings.climate;
    // Under a vault the bitumen is polished and never quite dry: the lamps stretch in it
    color *= 1.0 - 0.28 * cover;
    rough = mix(rough, 0.27 + relief * 0.16, cover * 0.85 * (1.0 - max(paint * wear, on_kerb) * 0.6));
    tn = normalize(vec3(tn.xy * (1.0 - cover * 0.35), tn.z));
    // The wheels carry the rain in: the road dries little by little, and it is damp again before the way out
    let dry = in.color.a;
    let wet = climate.ground.x * mix(1.0, mix(0.78, 0.05, dry), cover);
    let depth_map = textureSample(puddle_map, puddle_sampler, vec2(1.0 - in.uv.x, along / len)).r;
    // No water stands from the mouth of a tunnel inwards: it would mirror a sky that is not there
    let level = climate.ground.z * (1.0 - cover) * (1.0 - smoothstep(0.0, 0.25, in.color.b));
    // A puddle fills from its deepest point; stones and ribs break its shore
    let film = smoothstep(-0.03, 0.36, depth_map * level * 1.5 - 0.13 - relief * 0.12 - on_kerb * 0.5 + (fine.x - 0.5) * 0.22 + (textureSample(noise_map, noise_sampler, p.xz / 3.7).y - 0.5) * 0.42);
    color = soak(color, wet, mix(0.95, 0.35, max(paint * wear, on_kerb)));
    rough = mix(rough, mix(0.34, 0.2, 1.0 - relief), wet * 0.85);
    tn = normalize(vec3(tn.xy * (1.0 - wet * 0.45), tn.z));
    color = mix(color, color * 0.55, film);
    // By night wet bitumen is black: all that is seen of it is what it mirrors
    color *= 1.0 - (0.34 + 0.22 * climate.wind.z) * (1.0 - climate.wind.w) * wet * (1.0 - max(paint * wear, on_kerb) * 0.8);
    color *= 1.0 - 0.74 * climate.wind.w * wet * (1.0 - max(paint * wear, on_kerb) * 0.7);
    rough = mix(rough, 0.035, film);
    ao = mix(ao, 1.0, film);
    var rings = vec2(0.0);
    if climate.ground.w > 0.01 && distance < 45.0 {
        rings = ripples(p.xz * 2.6, globals.time) * climate.ground.w * smoothstep(45.0, 25.0, distance) * 0.3 * (1.0 - cover);
    }
    // Every drop that hits the road throws up a tiny crown
    if climate.ground.w > 0.01 && distance < 32.0 {
        for (var k = 0; k < 2; k++) {
            let g = p.xz * (3.4 + f32(k) * 2.3) + f32(k) * 9.1;
            let h = hash22(floor(g) + f32(k) * 43.0);
            let beat = globals.time * (2.1 + h.x * 1.7) + h.y * 7.0;
            let place = hash22(floor(g) + floor(beat) * 1.37);
            let age = fract(beat);
            let r = length(fract(g) - 0.2 - place * 0.6);
            let crown = smoothstep(0.05, 0.0, abs(r - age * 0.17) - 0.012) * (1.0 - age) * step(place.x, climate.ground.w * 0.9) * smoothstep(32.0, 14.0, distance) * (1.0 - cover);
            color = mix(color, vec3(0.62, 0.66, 0.7), crown * mix(0.09, 0.07, climate.wind.w));
        }
    }
    let swell = (textureSample(noise_map, noise_sampler, p.xz / 3.1 + globals.time * 0.02).xy - 0.5) * 0.02;
    tn = normalize(mix(tn, vec3(rings + swell, 1.0), film));
    tn = normalize(tn + vec3(rings * 0.3 * wet * (1.0 - film), 0.0));

    // Snow: rolled in the middle, fresh on the sides, worn down to the bitumen where the wheels pass
    // Of the snow the tyres leave a slush that wears out
    let snow_level = climate.ground.y * mix(1.0, 0.55 * (1.0 - dry) * (1.0 - dry), cover);
    var shine = max(wet, cover * mix(0.8, 0.68, dry));
    var icy = 0.0;
    var crystal = vec4(n, 0.0);
    if snow_level > 0.001 {
        let night = climate.wind.w;
        // Long streaks drawn by the tyres
        let streak = textureSample(noise_map, noise_sampler, vec2(across / 3.4, along / 58.0));
        let fibre = textureSample(noise_map, noise_sampler, vec2(across / 0.85 + 0.37, along / 26.0));
        // Pairs of ruts: they wander, part and meet again
        let drift = (textureSample(noise_map, noise_sampler, vec2(along / 175.0, 0.21)).xy - 0.5) * vec2(2.6, 5.0);
        let wide = 0.20 + 0.10 * streak.y;
        var ruts = exp(-pow((abs(lane - drift.x) - 0.84) / wide, 2.0));
        ruts = max(ruts, 0.92 * exp(-pow((abs(across + bend * width * 0.08 - drift.y) - 0.84) / (wide * 0.85), 2.0)));
        ruts = max(ruts, 0.6 * exp(-pow((abs(lane * 0.6 + drift.x * 1.4 - 0.9) - 0.8) / 0.16, 2.0)));
        let side = smoothstep(kerb + 1.25, kerb + 0.15, edge + (fine.y - 0.5) * 0.9);
        var depth = 0.66 - ruts * (0.42 + 0.30 * streak.x) - (fibre.x - 0.5) * 0.75 - (streak.z - 0.5) * 0.35 + (fine.x - 0.5) * 0.3 + side * 0.55 - night * 0.25 * (1.0 - side);
        depth += (grain.z - 0.5) * 0.30 - (relief - 0.5) * 0.30;
        // The kerbs show in pieces between the patches of snow
        // The snow creeps over both of their edges, and no patch keeps the square outline of a block
        let creep = smoothstep(kerb * 0.50, 0.0, edge) * 0.62 + smoothstep(kerb * 0.58, kerb, edge) * 0.55;
        // Whole lengths are swept by the wheels, others stay buried: long soft shapes, never scraps
        let swept = textureSample(noise_map, noise_sampler, vec2(along / 64.0, 0.63 + sign(across) * 0.17)).x;
        let patch_ = 0.34 + (swept - 0.5) * 2.1 + (fine.y - 0.5) * 0.55 + (grain.x - 0.5) * 0.22 + creep;
        depth = mix(depth, patch_, on_kerb);
        let lies = depth * (0.25 + 0.75 * snow_level) + (snow_level - 1.0) * 0.2;
        // On the kerb the snow thins out to a dust that lets the red through
        let held = mix(smoothstep(0.34, 0.54, lies), max(smoothstep(0.22, 0.62, lies), 0.16 * snow_level * grain.y), on_kerb);

        let trodden = textureSample(albedo_maps, albedo_sampler, p.xz * 0.34, 13u);
        // Its picture is a little yellow: snow mixed with bitumen is a cold grey, or it would pass for sand in the sun
        let packed = vec4(mix(vec3(dot(trodden.rgb, vec3(0.3, 0.6, 0.1))), trodden.rgb, 0.25) * vec3(0.95, 1.0, 1.07), trodden.a);
        let packed_s = textureSample(surface_maps, albedo_sampler, p.xz * 0.34, 13u);
        let fresh = textureSample(albedo_maps, albedo_sampler, p.xz * 0.36, 7u);
        let fresh_s = textureSample(surface_maps, albedo_sampler, p.xz * 0.36, 7u);
        // Thin rolled snow lets the grey of the road through
        let clean = max(side, on_kerb);
        let rolled = packed.rgb * mix(vec3(0.54, 0.585, 0.65), vec3(1.02), smoothstep(0.42, 0.95, depth));
        // The wind has combed the fresh snow: low ridges, blue in their hollows
        let ridge = textureSample(noise_map, noise_sampler, vec2(across * 0.16 + along * 0.05, along * 0.021 - across * 0.03)).x * 0.65 + textureSample(noise_map, noise_sampler, vec2(across * 0.52, along * 0.09)).y * 0.35;
        let white = mix(rolled, fresh.rgb * mix(vec3(0.66, 0.74, 0.87), vec3(0.96), smoothstep(0.34, 0.62, ridge)), clean);
        // Bitumen under a film of ice and slush
        let bare = mix(color * 0.85, vec3(0.20, 0.215, 0.235), (0.30 + 0.3 * fibre.y) * (1.0 - on_kerb) * snow_level) * (1.0 - 0.55 * night * (1.0 - on_kerb));
        color = mix(mix(color, bare, snow_level), white, held);
        rough = mix(mix(rough, mix(0.42, 0.26, night), snow_level * (1.0 - on_kerb)), mix(packed_s.b * 0.78, fresh_s.b, clean), held);
        // The edge of a patch stands out of the road
        let rim = vec2(dpdx(held), dpdy(held));
        tn = normalize(mix(vec3(tn.xy * 0.6, tn.z), mix(tangent_normal(packed_s), tangent_normal(fresh_s), clean), held));
        ao = mix(ao, 1.0, held) * (1.0 - min(length(rim) * 1.5, 0.25));
        shine = max(shine, snow_level * night * (1.0 - held * 0.88) * 1.5);
        icy = snow_level * night * (1.0 - held) * (1.0 - on_kerb) * smoothstep(0.30, 0.62, fibre.z * 0.5 + fine.y * 0.5);
        crystal = glitter(p, n, distance);
        crystal.w *= held * (0.35 + 0.65 * clean);
        rough = mix(rough, 0.16, crystal.w);
    }

    let shelter = open_sky(contact_map, contact_sampler, p.xz, climate.season.z);
    color *= mix(0.50, 1.0, smoothstep(0.25, 1.0, shelter));
    ao *= shelter;
    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = clamp(rough, 0.03, 1.0);
    pbr_input.material.metallic = 0.0;
    pbr_input.material.reflectance = vec3(mix(0.42, 0.5, wet));
    // Deep in a tunnel the lamps and the walls replace the sky
    let deep = in.color.b;
    // The sunlit walls on both sides light the road too; between them the sky is narrow
    let around = surroundings(bounce_map, contact_sampler, p, n, climate.season.z);
    let sky_seen = mix(0.42, 1.0, around.sky);
    pbr_input.diffuse_occlusion = vec3(ao * (1.0 - deep) * sky_seen);
    pbr_input.specular_occlusion = 1.0 - deep;
    // The packed surface has no room for the line above: without this the sky would shine in the tunnel
    pbr_input.material.reflectance *= 1.0 - deep;
    // A puddle far ahead mirrors the slopes and the houses, never the white of the sky alone
    pbr_input.material.reflectance *= 1.0 - 0.45 * film * smoothstep(12.0, 45.0, distance) * (1.0 - climate.wind.w);
    // Its water is dark before it is a mirror: seen from above, the bitumen shows through
    pbr_input.material.reflectance *= 1.0 - 0.40 * film * (1.0 - climate.wind.w) * saturate(dot(normalize(view.world_position - p), vec3(0.0, 1.0, 0.0)) * 3.0);
    // and by night the even light of the engine's sky would make it a white stain
    pbr_input.material.reflectance *= 1.0 - 0.86 * film * climate.wind.w;
    // nor may the moon be the only light in the water: the shadow of a kart would be a black hole in it
    pbr_input.material.reflectance *= 1.0 - 0.62 * wet * climate.wind.w;
    pbr_input.material.emissive = vec4((color * ao * 165.0 + 0.30) * settings.bounce.rgb * deep * view.exposure, 0.0);
    // By a fine day the whole blue sky lights the road: its shade is cool and readable, never a black hole
    pbr_input.material.emissive += vec4(color * ao * vec3(0.80, 0.88, 1.02) * 2700.0 * sky_seen * climate.sun.w * (1.0 - climate.wind.w) * (1.0 - deep) * view.exposure, 0.0);
    pbr_input.material.emissive += vec4(color * ao * around.light * 0.3183 * climate.sun.w * (1.0 - deep) * view.exposure, 0.0);
    pbr_input.N = normalize(mix(vec3(n.x + tn.x, n.y * tn.z, n.z + tn.y), crystal.xyz, crystal.w));

    // The lamps in the wet road: broken streaks on the grain of the asphalt, clean images in the puddles
    let thunder = climate.wind.z * (1.0 - climate.wind.w);
    if shine > 0.02 && (settings.glints[1].w > 0.0 || thunder > 0.02) {
        let eye = normalize(view.world_position - p);
        // The grain is finer than a pixel in the distance: there it only widens the streaks
        let near = smoothstep(55.0, 6.0, distance);
        // Under a vault water drips and runs, it does not stand: no pool cuts the streaks of the lanterns
        let pool = film * (1.0 - 0.85 * deep);
        let ground = normalize(mix(n, pbr_input.N, mix(0.08, 0.30, near) * (1.0 - pool * 0.5)));
        // Water stands in the hollows, in patches: the streaks are cut by the drier crests
        let patches = max(smoothstep(0.28, 0.68, broad.z * 0.35 + fine.y * 0.45 + grain.x * 0.25 - relief * 0.16), icy);
        let r = mix(mix(0.31, mix(0.20, 0.25, deep), patches), 0.16, pool);
        // Each stone that sticks out of the water catches a spark or stays dark
        let sparkle = mix(1.0, mix(0.80, 0.46, deep) + mix(0.42, 1.15, deep) * smoothstep(0.25, 0.85, relief), near * (1.0 - pool));
        let sheen = shine * (1.0 + icy * 0.8) * sparkle * mix(mix(0.36, 1.12, patches), 1.25, pool) * (1.0 - on_kerb * 0.35) * mix(1.0, 2.1, deep);
        var sum = vec3(0.0);
        for (var i = 0; i < 64; i++) {
            let light = settings.glints[i * 2 + 1];
            if light.w <= 0.0 { break; }
            sum += glint(p, ground, eye, r, settings.glints[i * 2], light.rgb);
        }
        // The night sky, deep blue, in what lies flat
        let sky = vec3(0.13, 0.19, 0.74) * climate.wind.w * (0.40 + 0.84 * pow(1.0 - saturate(dot(ground, eye)), 4.0)) * mix(0.16, 0.62, max(film * 0.75, patches * 0.6)) * 3.2;
        // Bright enough to glow, never enough to burn a hole in the picture
        // and what is brightest goes pale rather than turning into a flat patch of orange
        let most = max(sum.r, max(sum.g, sum.b));
        let top = mix(5200.0, 60.0, climate.wind.w);
        sum = mix(sum, vec3(most) * vec3(1.0, 0.86, 0.66), 0.55 * smoothstep(0.3, 2.5, most / top)) / (1.0 + most / top);
        pbr_input.material.emissive += vec4((sum + sky * (1.0 - deep)) * sheen * view.exposure, 0.0);
        // By day a flooded road mirrors the dark decks and the bright gaps of the storm, broken by its ripples
        let gloom = max(thunder, (1.0 - climate.sun.w) * (1.0 - climate.wind.w) * saturate(climate.ground.w * 2.0));
        if gloom > 0.02 {
            // The even grey sky of the engine would only wash out the one drawn here
            // but what the screen holds, fronts of houses, trees and rails, must still show in the water
            pbr_input.material.reflectance *= 1.0 - 0.42 * gloom * max(film, wet);
            let wavy = normalize(vec3(ground.x + (fine.z - 0.5) * 0.05 + rings.x * 0.05, ground.y, ground.z + (fine.y - 0.5) * 0.05 + rings.y * 0.05));
            var up = reflect(-eye, wavy);
            up.y = abs(up.y) + 0.02;
            up = normalize(up);
            let at = storm_place(up);
            let broad_ = textureSampleLevel(noise_map, noise_sampler, at, 0.0);
            let rainy = vec3(0.80, 0.87, 0.96) * (0.45 + 1.1 * smoothstep(0.35, 0.7, broad_.x));
            let above = mix(rainy, storm_sky(up, broad_, textureSampleLevel(noise_map, noise_sampler, at * 3.0, 1.0), climate.sun.xyz), thunder);
            // Low above the horizon stand the slopes and the trees: they hide the sky from the road ahead
            let around = textureSampleLevel(noise_map, noise_sampler, vec2(atan2(up.x, up.z) * 0.6366198, 0.37), 2.0).x;
            let trunk = textureSampleLevel(noise_map, noise_sampler, vec2(atan2(up.x, up.z) * 2.2281692 + (fine.y - 0.5) * 0.015, 0.13), 1.0).y;
            let open = smoothstep(0.04, 0.20, up.y - 0.05 + (around - 0.5) * 0.50 + (trunk - 0.5) * 0.62 + (grain.y - 0.5) * 0.05);
            // Walls, trees and lit windows, drawn out into tall streaks of colour
            let column = textureSampleLevel(noise_map, noise_sampler, vec2(atan2(up.x, up.z) * 1.273240 + (fine.x - 0.5) * 0.02, 0.71), 1.0);
            var low_ = mix(vec3(0.10, 0.17, 0.09), vec3(0.50, 0.41, 0.31), smoothstep(0.42, 0.62, column.y)) * (0.35 + 1.5 * column.x);
            low_ += vec3(1.0, 0.66, 0.34) * 1.9 * smoothstep(0.58, 0.74, column.z);
            let seen = mix(low_, above, open);
            let facing = 1.0 - saturate(dot(wavy, eye));
            // The film keeps some of the sky right up to the wheels
            let mirror = 0.18 + 0.72 * facing * facing * facing * sqrt(facing);
            let flood = mix(0.46 + patches * 0.44, 1.05, film) * (1.0 - on_kerb * 0.7) * (1.0 - paint * wear * 0.5);
            let grey = mix(2100.0, 1150.0, thunder) * pow(max(climate.sun.y, 0.02), 0.7);
            pbr_input.material.emissive += vec4(seen * grey * mirror * flood * shine * gloom * (1.0 - deep) * view.exposure, 0.0);
        }
    }

@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
