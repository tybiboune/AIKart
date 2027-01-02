// Lakes: small waves carried by the wind, colour from the depth of the water, foam along the shore.
// The sheet is opaque: what lies underneath is painted from the map of the land, and the reflections
// come from the sky and from the screen.

import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::mesh_bindings::mesh;
import package::gfx::shaders::common::{Climate, ripples};

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{VertexOutput, FragmentOutput}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct WaterSettings {
    climate: Climate,
    /// x: side of the land, y: level of the water, z: 1 for the clear water of the sea
    land: vec4<f32>,
}
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;
@group(3) @binding(100) var height_map: texture_2d<f32>;
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: WaterSettings;

fn bed(p: vec2<f32>) -> f32 {
    let cells = f32(textureDimensions(height_map).x - 1u);
    let g = clamp((p / settings.land.x + 0.5) * cells, vec2(0.0), vec2(cells - 0.001));
    let i = vec2<i32>(floor(g));
    let f = fract(g);
    let a = mix(textureLoad(height_map, i, 0).r, textureLoad(height_map, i + vec2(1, 0), 0).r, f.x);
    let b = mix(textureLoad(height_map, i + vec2(0, 1), 0).r, textureLoad(height_map, i + vec2(1, 1), 0).r, f.x);
    return mix(a, b, f.y);
}

/// Slope of one train of waves, from the finite differences of the noise
fn waves(p: vec2<f32>, scale: f32, drift: vec2<f32>) -> vec2<f32> {
    let uv = p / scale + drift;
    let e = 1.0 / 256.0;
    let c = textureSample(noise_map, noise_sampler, uv).xy;
    let x = textureSample(noise_map, noise_sampler, uv + vec2(e, 0.0)).xy;
    let y = textureSample(noise_map, noise_sampler, uv + vec2(0.0, e)).xy;
    return vec2(x.x + x.y - c.x - c.y, y.x + y.y - c.x - c.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let climate = settings.climate;
    let p = in.world_position.xyz;
    let time = globals.time;
    let distance = length(view.world_position - p);
    let wind = climate.wind.xy;
    let force = length(wind);
    let along = wind / max(force, 0.001);
    let depth = max(settings.land.y - bed(p.xz), 0.0);

    var slope = waves(p.xz, 23.0, -along * time * 0.018) * 1.0;
    slope += waves(p.xz, 11.0, vec2(along.y, -along.x) * time * 0.021 - along * time * 0.02) * 0.75;
    slope += waves(p.xz, 4.3, -along * time * 0.07) * 0.5 * (1.0 - smoothstep(20.0, 90.0, distance));
    let calm = smoothstep(0.0, 1.2, depth) * 0.8 + 0.2;
    // Out at sea the long swell is still seen from afar
    slope += waves(p.xz, 71.0, -along * time * 0.011) * 1.1 * settings.land.z * smoothstep(20.0, 160.0, distance);
    // Seen from the bank the ripples run together into streaks: they calm down before they can
    let flatter = 1.0 - 0.72 * smoothstep(0.32, 0.05, normalize(view.world_position - p).y) * (1.0 - settings.land.z * 0.6);
    slope *= (0.55 + force * 0.5) * calm * flatter;
    if climate.ground.w > 0.01 && distance < 60.0 {
        slope += ripples(p.xz * 1.6, time) * climate.ground.w * 0.3;
    }
    let n = normalize(vec3(-slope.x, 1.0, -slope.y));

    // What the eye sees through the surface: light is absorbed along its slanted path
    let V = normalize(view.world_position - p);
    let path = depth * (1.0 + 1.0 / max(V.y, 0.25));
    let sea = settings.land.z;
    let through = exp(-path * mix(vec3(1.9, 0.72, 0.60), vec3(0.60, 0.165, 0.110), sea));
    var sand = mix(vec3(0.17, 0.145, 0.09), vec3(0.46, 0.42, 0.30), sea);
    if sea > 0.0 && depth < 14.0 {
        // Meadows of weed and stones on the pale floor, seen bent through the waves, and the net of light on them
        let q = p.xz + slope * min(depth, 3.0) * 1.6;
        let weed = textureSample(noise_map, noise_sampler, q / 47.0).x * 0.65 + textureSample(noise_map, noise_sampler, q / 9.0).x * 0.35;
        sand = mix(sand, vec3(0.055, 0.075, 0.045), smoothstep(0.50, 0.64, weed) * 0.85);
        let a = textureSample(noise_map, noise_sampler, q / 6.0 + time * 0.012).x;
        let b = textureSample(noise_map, noise_sampler, q / 5.0 - time * 0.015).x;
        let net = pow(1.0 - min(abs(a - b) * 5.0, 1.0), 4.0) * exp(-depth * 0.35);
        sand *= 0.88 + net * 0.75 * (1.0 - climate.wind.z) * (1.0 - smoothstep(25.0, 90.0, distance));
    }
    // Turquoise over the shelf, then the blue of the open sea
    let open_sea = mix(vec3(0.008, 0.150, 0.190), vec3(0.002, 0.036, 0.135), max(smoothstep(2.0, 18.0, depth), 0.92 * smoothstep(70.0, 260.0, distance)));
    let deep = mix(vec3(0.006, 0.046, 0.078), open_sea, sea);
    var color = mix(deep, sand, through);

    let pattern = textureSample(noise_map, noise_sampler, p.xz / 5.0 + slope * 0.2).x;
    let lap = sin(depth * 9.0 - time * 1.1 + pattern * 5.0) * 0.5 + 0.5;
    var foam = smoothstep(0.42, 0.0, depth) * smoothstep(0.42, 0.72, pattern * 0.75 + lap * 0.35);
    // Along a lake it only gathers here and there
    foam *= mix(0.55 * smoothstep(0.50, 0.66, textureSample(noise_map, noise_sampler, p.xz / 19.0).y), 1.0, sea);
    if sea > 0.0 {
        // The swell breaks on the rocks and at the foot of the cliffs, and leaves its lace behind
        var close = depth;
        for (var k = 0; k < 4; k++) {
            let a = f32(k) * 1.5708 + 0.6;
            close = min(close, max(settings.land.y - bed(p.xz + vec2(cos(a), sin(a)) * 2.6), 0.0));
        }
        let lace = textureSample(noise_map, noise_sampler, p.xz / 7.3 + slope * 0.3 - along * time * 0.01).x;
        let surge = 0.55 + 0.45 * sin(time * 0.7 + (p.x + p.z) * 0.09);
        foam = max(foam, smoothstep(1.3, 0.1, close) * smoothstep(0.62 - surge * 0.2, 0.80 - surge * 0.16, lace * 0.6 + pattern * 0.5));
        // Crests that turn white offshore when the wind rises
        foam = max(foam, smoothstep(0.80, 0.90, lace * 0.55 + pattern * 0.5) * smoothstep(3.0, 9.0, depth) * smoothstep(0.3, 2.0, force) * 0.75);
        // Dark and light water in long bands
        let band = textureSample(noise_map, noise_sampler, vec2(dot(p.xz, along) / 95.0, dot(p.xz, vec2(-along.y, along.x)) / 310.0) + time * 0.002).x;
        color *= 0.50 + 1.00 * smoothstep(0.25, 0.75, band);
    }
    color = mix(color, vec3(0.72, 0.76, 0.77), foam * 0.75);

    // Frozen over when the snow holds
    let ice = smoothstep(0.55, 0.9, climate.ground.y);
    color = mix(color, vec3(0.46, 0.55, 0.62) * (0.8 + pattern * 0.4), ice);

    var pbr_input = pbr_types::pbr_input_new();
    pbr_input.flags = mesh[in.instance_index].flags;
    pbr_input.frag_coord = in.position;
    pbr_input.world_position = in.world_position;
    pbr_input.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr_input.V = pbr_functions::calculate_view(in.world_position, pbr_input.is_orthographic);
    pbr_input.world_normal = vec3(0.0, 1.0, 0.0);
    pbr_input.N = normalize(mix(n, vec3(0.0, 1.0, 0.0), ice * 0.9));
    pbr_input.material.base_color = vec4(color, 1.0);
    // Waves too small to be drawn blur the reflections instead
    pbr_input.material.perceptual_roughness = mix(mix(0.07, 0.24, smoothstep(20.0, 400.0, distance)), 0.6, max(foam, ice * 0.5));
    // Afar the slopes of the waves face the eye: the sea keeps its own blue
    pbr_input.material.reflectance = vec3(mix(0.36, mix(0.36, 0.17, smoothstep(15.0, 260.0, distance)), sea));
    pbr_input.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE | pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr_input.diffuse_occlusion = vec3(0.4);
    // The trees and the slopes of the far bank stand upside down in a lake, drawn out by the ripples
    let mirror = reflect(-V, normalize(mix(vec3(0.0, 1.0, 0.0), n, 0.45)));
    let across = p.xz + normalize(mirror.xz + vec2(0.0001)) * 70.0;
    let trees = textureSampleLevel(noise_map, noise_sampler, across / 160.0, 0.0).x * 0.6 + textureSampleLevel(noise_map, noise_sampler, across / 38.0, 0.0).y * 0.4;
    let shore = smoothstep(0.10 + trees * 0.55, trees * 0.40 - 0.06, max(mirror.y, 0.0)) * (1.0 - sea) * (1.0 - ice) * (1.0 - foam);
    pbr_input.material.reflectance *= 1.0 - 0.80 * shore;
    pbr_input.material.base_color = vec4(mix(pbr_input.material.base_color.rgb, vec3(0.034, 0.054, 0.032) * (0.6 + trees), shore * 0.85), 1.0);
    // At the very edge a film of water over the mud: no hard line between the two
    pbr_input.material.reflectance *= mix(smoothstep(0.0, 0.22, depth + (pattern - 0.5) * 0.12), 1.0, ice);
    if sea > 0.0 && climate.sun.w > 0.3 {
        // The sun breaks into sparks on the crests, thicker under it
        let below = pow(saturate(dot(reflect(-V, vec3(0.0, 1.0, 0.0)), climate.sun.xyz)), 5.0);
        let size = 1.0 + distance / 60.0;
        let one = textureSampleLevel(noise_map, noise_sampler, p.xz / (1.9 * size) + along * time * 0.11, 0.0).x;
        let two = textureSampleLevel(noise_map, noise_sampler, p.xz / (2.7 * size) - vec2(along.y, along.x) * time * 0.09, 0.0).y;
        let spark = smoothstep(0.62, 0.72, one * 0.5 + two * 0.5) * (0.06 + below) * sea * (1.0 - climate.wind.w) * climate.sun.w * (1.0 - ice);
        pbr_input.material.emissive = vec4(vec3(1.0, 0.93, 0.80) * 42000.0 * spark * view.exposure, 0.0);
    }
    // A stormy sky lies dark on the water
    pbr_input.material.reflectance *= 1.0 - 0.18 * climate.wind.z * (1.0 - climate.wind.w);
@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
