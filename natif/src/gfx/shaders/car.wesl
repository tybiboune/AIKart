// Lacquer, chrome and gold. What makes them is what they mirror: a sky with its clouds, a line of trees and slopes that
// streams past, the road below and the sun. The probes of the engine are too coarse to draw it on shapes this small, so
// that world is drawn here, for one direction and one place.
// colour.rgb: tint, colour.a: how clean the lacquer is.

import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::mesh_view_bindings::view;
import package::gfx::shaders::common::Climate;

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{VertexOutput, FragmentOutput}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct CarSettings {
    climate: Climate,
    /// x: 0 lacquer, 1 chrome, 2 gold, 3 glass, 4 rubber and matt parts; y: 1 under a vault; z: light the gold gives by itself (cd/m2)
    options: vec4<f32>,
}
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: CarSettings;

/// The light that comes from a direction (cd/m2). `blur`: 0 for a mirror, 1 for brushed metal
fn world(r: vec3<f32>, p: vec3<f32>, blur: f32) -> vec3<f32> {
    let climate = settings.climate;
    let night = climate.wind.w;
    let clear = climate.sun.w;
    let bright = pow(max(climate.sun.y, 0.02), 0.6);
    let flat_ = normalize(r.xz + vec2(0.0001, 0.0));
    // The scenery stands on a wide ring around the vehicle: its outline slides along the bodywork with the speed
    let hit = p.xz + flat_ * 16.0;
    let far = textureSampleLevel(noise_map, noise_sampler, hit / 43.0, blur * 3.0);
    let close = textureSampleLevel(noise_map, noise_sampler, vec2(hit.x + hit.y, r.y * 14.0 + hit.x - hit.y) / 12.0, 2.0 + blur * 4.0);

    if settings.options.y > 0.5 {
        // Stones in the light of the lanterns, that pass one after the other on both sides
        let dim = 1.0 - night * 0.994;
        let height = smoothstep(-0.1, 0.35, r.y) * smoothstep(1.0, 0.45, r.y);
        var light = vec3(1.0, 0.70, 0.42) * (70.0 + 620.0 * height * (0.4 + close.x));
        let lamp = smoothstep(0.17 + blur * 0.2, 0.0, abs(r.y - 0.42)) * smoothstep(0.50, 0.58, far.x);
        light += vec3(1.0, 0.72, 0.42) * 6800.0 * lamp;
        // The wet road below sends the lanterns back, broken up
        let floor_ = vec3(1.0, 0.68, 0.38) * (26.0 + 420.0 * smoothstep(0.50, 0.66, close.x) * smoothstep(-0.75, -0.15, r.y));
        return mix(floor_, light, smoothstep(-0.10 - blur * 0.4, 0.06 + blur * 0.3, r.y)) * dim;
    }

    let up = max(r.y, 0.0);
    let clouds = textureSampleLevel(noise_map, noise_sampler, r.xz / (up + 0.32) * 0.20 + p.xz / 380.0, blur * 4.0);
    let heap = smoothstep(0.47, 0.60, clouds.x);
    let blue = mix(vec3(7000.0, 8200.0, 9400.0), vec3(1350.0, 2900.0, 6400.0), sqrt(up));
    let cover = vec3(2300.0, 2500.0, 2750.0) * (0.45 + 1.1 * clouds.x) * (1.0 - 0.55 * climate.wind.z);
    let day = mix(cover, mix(blue, vec3(15500.0, 15000.0, 14200.0), heap * 0.85), clear) * bright;
    let dark = vec3(0.24, 0.42, 1.05) * (0.5 + clouds.x);
    var light = mix(day, dark, night);

    // Trees, roofs and slopes against the sky
    let line_ = 0.05 + 0.85 * smoothstep(0.40, 0.72, far.x) + (close.y - 0.5) * 0.05;
    let open = smoothstep(line_ - 0.03 - blur * 0.3, line_ + 0.03 + blur * 0.3, r.y);
    let leaves = mix(vec3(500.0, 680.0, 260.0), vec3(900.0, 560.0, 190.0), climate.season.x);
    let snowy = mix(leaves, vec3(2200.0, 2500.0, 2900.0), climate.ground.y * 0.7);
    var slope = mix(snowy * (0.35 + 1.6 * close.x) * mix(0.30, 1.35, clear) * bright, vec3(0.05, 0.05, 0.06), night);
    // At night the windows and the lamps of the street
    slope += vec3(1.0, 0.62, 0.28) * 22.0 * night * smoothstep(0.64, 0.76, close.x) * smoothstep(0.02, 0.2, r.y) * smoothstep(0.7, 0.35, r.y);
    light = mix(slope, light, open);

    // The road, dark right under the vehicle where its own shadow lies
    let grey = mix(vec3(3300.0, 3100.0, 2850.0), vec3(8800.0, 9200.0, 9900.0), climate.ground.y);
    let road = mix(grey * mix(0.16, 1.0, clear) * bright, vec3(0.05, 0.06, 0.09), night) * mix(1.0, 0.12, smoothstep(-0.25, -0.85, r.y));
    light = mix(light, road, smoothstep(0.03 + blur * 0.3, -0.05 - blur * 0.3, r.y));

    // The sun itself, wide enough to be seen
    let sun = max(dot(r, climate.sun.xyz), 0.0);
    light += vec3(1.0, 0.90, 0.74) * clear * (1.0 - night) * mix(230000.0 * pow(sun, 1400.0) + 9000.0 * pow(sun, 60.0), 14000.0 * pow(sun, 18.0), blur);
    return light;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let climate = settings.climate;
    let tint = in.color.rgb;
    let eye = normalize(view.world_position - p);
    var n = normalize(in.world_normal);
    // Polygons seen past their edge would mirror what lies behind them
    n = normalize(n + eye * max(0.04 - dot(n, eye), 0.0));
    let slant = 1.0 - saturate(dot(n, eye));
    let fresnel = slant * slant * slant * slant * slant;
    let r = reflect(-eye, n);

    var glow = vec3(0.0);
    var veil = 1.0;
    // What the scenery sends back into the shade, and a thin edge of light: the kart never drowns in a dark place
    let night = climate.wind.w;
    let vault = saturate(settings.options.y);
    let gloom = (1.0 - climate.sun.w) * (1.0 - night);
    // Stronger from above: a light without direction would flatten the shapes
    let lift = (mix(110.0 * gloom, 165.0, vault) * (1.0 - night) + mix(0.42, 1.15, vault) * night) * mix(0.30, 1.35, saturate(n.y * 0.5 + 0.5));
    let rim = slant * slant * slant * (vec3(0.55, 0.70, 1.0) * 0.95 * night + vec3(1.0, 0.80, 0.55) * 260.0 * vault * (1.0 - night));
    if settings.options.x < 0.5 {
        let clean = saturate(in.color.a);
        // Place on the bodywork: along it, and above the ground
        var place = vec2(0.0, -9.0);
@if(VERTEX_UVS_A)
        place = in.uv;
        // Panels meet along thin dark gaps, with an edge that catches the light
        var gap = 0.0;
        var edge = 0.0;
        if place.y > -5.0 {
            let wide = fwidth(place) + 0.0004;
            let from_seam = vec2(abs(fract((place.x + 0.27) / 0.83) - 0.5) * 0.83, abs(place.y - 0.515));
            let shown = smoothstep(vec2(0.020), vec2(0.004), wide);
            let cut = (1.0 - smoothstep(vec2(0.0035), vec2(0.0035) + wide, from_seam)) * shown;
            let lit = (1.0 - smoothstep(vec2(0.010), vec2(0.010) + wide, from_seam)) * shown;
            gap = max(cut.x, cut.y);
            edge = max(lit.x, lit.y) * (1.0 - gap);
        }
        // Pigment, flakes of metal under it that shine in the direction of the light, and the lacquer over both
        // In winter the splashes are snow, and some of it holds on what looks up
        var powder = saturate(((1.0 - clean) * 1.4 + 0.45 * smoothstep(0.82, 0.99, n.y)) * smoothstep(0.35, 0.8, climate.ground.y));
        // in crusts with clean lacquer between them, never a veil that would turn red to pink
        let crust = textureSampleLevel(noise_map, noise_sampler, place * 1.7 + n.xz * 0.21, 0.0);
        powder = smoothstep(0.30, 0.42, powder * (0.45 + crust.x * 0.9)) * 0.92;
        pbr_input.material.base_color = vec4(mix(tint * 0.66, vec3(0.78, 0.83, 0.90), powder), 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = mix(0.72, 0.40, clean);
        pbr_input.material.reflectance = vec3(0.12);
        let flakes = tint * world(normalize(mix(r, n, 0.35)), p, 1.0) * 0.30 * clean;
        let coat = world(r, p, 0.16) * (0.075 + 0.86 * pow(slant, 3.2)) * mix(0.12, 1.0, clean);
        glow = ((flakes + coat) * (1.0 + edge * 0.7) + tint * lift + rim) * (1.0 - powder) * (1.0 - gap * 0.9);
        pbr_input.material.base_color *= vec4(vec3(1.0 - gap * 0.88), 1.0);
    } else if settings.options.x < 1.5 {
        // Chrome: nothing but its reflections
        let worn = saturate(max(tint.r, max(tint.g, tint.b)));
        pbr_input.material.base_color = vec4(tint * 0.10, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.35;
        pbr_input.material.reflectance = vec3(0.2);
        glow = world(r, p, mix(0.36, 0.05, worn)) * mix(tint * 0.88 + 0.05, vec3(0.9), fresnel) + tint * lift * 0.5 + rim;
    } else if settings.options.x > 2.5 && settings.options.x < 3.5 {
        // Tinted glass: a mirror at a slant, and in front of the eye the dark of the cabin
        let shine_ = 0.07 + 0.88 * fresnel;
        veil = 0.87 + 0.12 * fresnel;
        glow = world(r, p, 0.0) * shine_ / veil + rim * 0.4;
        pbr_input.material.base_color = vec4(0.0, 0.0, 0.0, 1.0);
    } else if settings.options.x > 3.5 {
        // Rubber and dull parts: grey rather than black, with a broad sheen and the light of the place in their hollows
        pbr_input.material.base_color = vec4(tint, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.72;
        pbr_input.material.reflectance = vec3(0.24);
        glow = (tint * 1.5 + 0.012) * lift * 1.6 + world(r, p, 1.0) * (0.007 + 0.075 * pow(slant, 3.0)) + rim * 0.35;
    } else {
        // Struck gold: polished reliefs, duller hollows
        pbr_input.material.base_color = vec4(vec3(1.0, 0.56, 0.10) * tint * 0.42, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.34;
        pbr_input.material.reflectance = vec3(0.35);
        let metal = mix(vec3(1.0, 0.62, 0.16), vec3(1.0, 0.92, 0.66), fresnel);
        glow = (world(r, p, 0.22) * 0.80 + settings.options.z) * metal * tint;
    }
    pbr_input.N = n;
    pbr_input.material.emissive = vec4(glow * view.exposure, 0.0);

@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    if settings.options.x > 2.5 && settings.options.x < 3.5 {
        out.color = main_pass_post_lighting_processing(pbr_input, vec4(glow * view.exposure, veil));
        return out;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
