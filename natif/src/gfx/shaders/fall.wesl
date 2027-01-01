// The waterfall of the gorge: sheets that tear as they fall, the basin that boils under them, and the mist.
// uv: metres across and along the fall (corners of the sheet for the mist)
// colour: seed, kind (0 fall, 1 basin, 2 mist), then: strength at the edges or size, and how broken the water is

import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};
import bevy_pbr::render::mesh_functions::{get_world_from_local, mesh_position_local_to_world};
import bevy_pbr::render::shadows::fetch_directional_shadow;
import bevy_pbr::render::view_transformations::{position_world_to_clip, depth_ndc_to_view_z};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@group(3) @binding(0) var<uniform> settings: vec4<f32>;
@group(3) @binding(1) var water_map: texture_2d<f32>;
@group(3) @binding(2) var water_sampler: sampler;
@group(3) @binding(3) var noise_map: texture_2d<f32>;
@group(3) @binding(4) var noise_sampler: sampler;

struct Corner {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(5) data: vec4<f32>,
}
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) data: vec4<f32>,
    @location(2) world: vec3<f32>,
    @location(3) normal: vec3<f32>,
}

@vertex
fn vertex(in: Corner) -> Out {
    var out: Out;
    var world = mesh_position_local_to_world(get_world_from_local(in.instance), vec4(in.position, 1.0)).xyz;
    if in.data.y > 1.5 {
        // The mist swells, rises and starts again
        let life = fract(globals.time * mix(0.13, 0.22, in.data.x) + in.data.x * 7.0);
        let ahead = normalize(world - view.world_position);
        let side = normalize(cross(ahead, vec3(0.0, 1.0, 0.0)));
        let up = cross(side, ahead);
        world += vec3(0.0, life * 1.1, 0.0);
        world += (side * in.uv.x + up * in.uv.y) * in.data.z * mix(0.55, 1.3, life);
        out.data = vec4(in.data.xyz, in.data.w * smoothstep(0.0, 0.25, life) * smoothstep(1.0, 0.45, life));
    } else {
        out.data = in.data;
    }
    out.position = position_world_to_clip(world);
    out.uv = in.uv;
    out.world = world;
    out.normal = in.normal;
    return out;
}

/// Light that reaches white water: the sun when it is not hidden, a part of it through the sheet, and the blue of the sky
fn lit(world: vec3<f32>, normal: vec3<f32>, place: vec4<f32>) -> vec3<f32> {
    let sun = lights.directional_lights[0];
    let seen = fetch_directional_shadow(0u, vec4(world, 1.0), sun.direction_to_light, depth_ndc_to_view_z(place.z), place.xy);
    let facing = saturate(dot(normal, sun.direction_to_light) * 0.55 + 0.45);
    let sky = lights.ambient_color.rgb + sun.color.rgb * vec3(0.040, 0.054, 0.072);
    return (sun.color.rgb * facing * seen * 0.318 + sky) * 0.66;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let frozen = settings.x;
    let time = globals.time * (1.0 - frozen);
    let kind = in.data.y;
    var colour = vec3(0.0);
    var alpha = 0.0;
    let light = lit(in.world, normalize(in.normal), in.position);
    if kind < 0.5 {
        let seed = in.data.x;
        let broken = in.data.w;
        // Two sheets at two speeds: they tear and close again, and never show that they repeat
        let a = textureSample(water_map, water_sampler, vec2(in.uv.x / 4.6 + seed, in.uv.y / 8.5 - time * 0.72 + seed * 3.0));
        let b = textureSample(water_map, water_sampler, vec2(in.uv.x / 2.9 + seed * 5.0, in.uv.y / 6.1 - time * 1.05));
        let threads = textureSample(noise_map, noise_sampler, vec2(in.uv.x * 0.62 + seed, in.uv.y * 0.035 - time * 0.16)).x;
        let drops = textureSample(noise_map, noise_sampler, vec2(in.uv.x * 0.9 - seed, in.uv.y * 0.30 - time * 1.9)).y;
        var body = max(a.a * smoothstep(0.20, 0.60, threads + 0.14), b.a * 0.72 * smoothstep(0.42, 0.66, threads));
        // The sheet is made of drops: beaten fine as it falls, it frays into strings and bursts
        let beaten = textureSample(noise_map, noise_sampler, vec2(in.uv.x * 2.3 + seed, in.uv.y * 0.36 - time * 1.9)).x * 0.55 + textureSample(noise_map, noise_sampler, vec2(in.uv.x * 4.9 - seed, in.uv.y * 0.80 - time * 2.6)).z * 0.45;
        let burst = smoothstep(0.34, 0.66, beaten);
        body = max(body * mix(0.52, 1.18, burst), 0.46 * smoothstep(0.44, 0.70, beaten) * smoothstep(0.24, 0.52, threads));
        // A veil of fine drops hangs between the strings and closes the sheet
        body = max(body, smoothstep(0.30, 0.66, beaten * 0.6 + drops * 0.4) * 0.40);
        // Where it strikes the steps it is all foam
        body = max(body, broken * smoothstep(0.40, 0.72, drops + broken * 0.12));
        alpha = saturate(body * 1.15) * in.data.z;
        alpha *= mix(0.58, 0.94, smoothstep(0.1, 0.9, body));
        // Thin water lets the dark rock through, thick water is white
        let vein = mix(a.r, b.r, 0.4) * (0.45 + 0.95 * smoothstep(0.30, 0.68, threads)) * (0.75 + 0.5 * drops) * mix(0.66, 1.16, burst);
        let white = mix(vec3(0.34, 0.43, 0.47), vec3(0.95, 0.98, 1.0), smoothstep(0.12, 0.85, body * vein * 1.25));
        colour = white * light;
        colour = mix(colour, vec3(0.55, 0.74, 0.88) * (0.55 + 0.6 * threads) * light, frozen);
        alpha = mix(alpha, saturate(alpha * 1.5), frozen);
    } else if kind < 1.5 {
        // The basin: dark and clear at its edges, white where the water falls into it
        let p = in.uv;
        let outward = normalize(p - vec2(0.0, 2.3) + vec2(0.0001));
        let drift = outward * time * 0.05;
        let lace = textureSample(noise_map, noise_sampler, p / 3.1 - drift).x * 0.6 + textureSample(noise_map, noise_sampler, p / 1.3 - drift * 2.2).y * 0.5;
        let foam = smoothstep(0.74 - 0.42 * in.data.w, 1.00 - 0.34 * in.data.w, lace);
        let ahead = normalize(in.world - view.world_position);
        let glance = pow(1.0 - saturate(-ahead.y), 4.0);
        let deep = vec3(0.018, 0.050, 0.046) * light;
        colour = mix(deep + light * vec3(0.42, 0.55, 0.62) * (0.04 + 0.45 * glance), vec3(0.90, 0.94, 0.95) * light, foam);
        colour = mix(colour, vec3(0.52, 0.66, 0.74) * light, frozen);
        alpha = 0.94;
    } else {
        let r = dot(in.uv, in.uv);
        let puff = textureSample(noise_map, noise_sampler, in.uv * 0.17 + vec2(in.data.x * 9.0, in.data.x * 5.0 - time * 0.02)).x;
        alpha = saturate(1.0 - r) * saturate(1.0 - r) * smoothstep(0.22, 0.78, puff) * in.data.w * 1.5;
        colour = vec3(0.90, 0.94, 0.97) * light;
    }
@if(DEPTH_PREPASS) {
    // Soft where it meets the rock and the ground
    let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
    let here = -depth_ndc_to_view_z(in.position.z);
    alpha *= saturate((behind - here) / select(0.10, 0.9, kind > 1.5) + select(0.25, 0.0, kind > 1.5));
}
    if alpha < 0.004 { discard; }
    return vec4(colour * view.exposure, alpha);
}
