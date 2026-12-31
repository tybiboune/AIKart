// A shaft of sun under the trees: a soft sheet along the direction of the light, always turned to the eye.
// position: its foot, uv.x: across -1..1, uv.y: along 0..1, colour: half width, length, seed, strength

import bevy_pbr::render::mesh_view_bindings::{view, globals};
import bevy_pbr::render::shadows::fetch_directional_shadow;
import bevy_pbr::render::view_transformations::{position_world_to_clip, depth_ndc_to_view_z};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@group(3) @binding(0) var<uniform> light: vec4<f32>;
@group(3) @binding(1) var noise_map: texture_2d<f32>;
@group(3) @binding(2) var noise_sampler: sampler;
@group(3) @binding(3) var<uniform> to_sun: vec4<f32>;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(5) data: vec4<f32>,
}
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) data: vec4<f32>,
    @location(2) world: vec3<f32>,
}

@vertex
fn vertex(in: Corner) -> Out {
    var out: Out;
    let sun = to_sun.xyz;
    let middle = in.position + sun * in.data.y * in.uv.y;
    let side = cross(sun, normalize(middle - view.world_position));
    // It opens a little on its way down
    let wide = in.data.x * mix(1.25, 0.8, in.uv.y);
    let world = middle + side / max(length(side), 0.05) * in.uv.x * wide;
    out.position = position_world_to_clip(world);
    out.uv = in.uv;
    out.data = in.data;
    out.world = world;
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let sun = to_sun.xyz;
    let ray = in.world - view.world_position;
    let far = length(ray);
    let ahead = ray / far;
    let edge = 1.0 - in.uv.x * in.uv.x;
    // Finer rays inside the shaft, and dust that drifts through it
    let rays = textureSample(noise_map, noise_sampler, vec2(in.uv.x * in.data.x * 0.16 + in.data.z * 7.0, in.data.z * 3.0 + in.uv.y * 0.015)).x;
    let dust = textureSample(noise_map, noise_sampler, vec2(in.uv.x * in.data.x * 0.10 + in.data.z * 5.0 + globals.time * 0.006, in.uv.y * in.data.y * 0.055 - globals.time * 0.011)).y;
    var strength = edge * edge * edge * (0.35 + 0.65 * smoothstep(0.15, 0.85, rays)) * mix(0.55, 1.25, dust) * in.data.w;
    strength *= smoothstep(0.0, 0.14, in.uv.y) * smoothstep(1.0, 0.30, in.uv.y);
    // Air sends most of the light forward: shafts shine when we look towards the sun, and nearly vanish with it behind
    let towards = dot(ahead, sun);
    strength *= mix(0.22, 1.0, smoothstep(-0.5, 0.75, towards)) * smoothstep(0.06, 0.35, length(cross(ahead, sun)));
    strength *= smoothstep(3.0, 11.0, far) * smoothstep(105.0, 55.0, far);
@if(DEPTH_PREPASS) {
    let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
    let here = -depth_ndc_to_view_z(in.position.z);
    strength *= saturate((behind - here) / 1.4);
    // Over the open sky and the mountains no foliage cuts the light into beams
    strength *= mix(1.0, 0.12, smoothstep(90.0, 260.0, behind));
}
    if strength < 0.008 { discard; }
    let view_z = depth_ndc_to_view_z(in.position.z);
    strength *= mix(0.12, 1.0, fetch_directional_shadow(0u, vec4(in.world, 1.0), sun, view_z, in.position.xy));
    return vec4(light.rgb * strength * view.exposure, 0.0);
}
