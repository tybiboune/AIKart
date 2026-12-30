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
    /// x: side of the land, y: level of the water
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
    slope *= (0.55 + force * 0.5) * calm;
    if climate.ground.w > 0.01 && distance < 60.0 {
        slope += ripples(p.xz * 1.6, time) * climate.ground.w * 0.3;
    }
    let n = normalize(vec3(-slope.x, 1.0, -slope.y));

    // What the eye sees through the surface: light is absorbed along its slanted path
    let V = normalize(view.world_position - p);
    let path = depth * (1.0 + 1.0 / max(V.y, 0.25));
    let through = exp(-path * vec3(0.95, 0.36, 0.30));
    let sand = vec3(0.17, 0.145, 0.09);
    let deep = vec3(0.010, 0.040, 0.043);
    var color = mix(deep, sand, through);

    let pattern = textureSample(noise_map, noise_sampler, p.xz / 5.0 + slope * 0.2).x;
    let lap = sin(depth * 9.0 - time * 1.1 + pattern * 5.0) * 0.5 + 0.5;
    let foam = smoothstep(0.42, 0.0, depth) * smoothstep(0.42, 0.72, pattern * 0.75 + lap * 0.35);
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
    pbr_input.material.reflectance = vec3(0.36);
    pbr_input.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE | pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr_input.diffuse_occlusion = vec3(0.4);
@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
