// What the air does with light: halos around the lamps and the lit windows at night, and mist lying on the ground.
// position: the lamp, or the foot of a bank of mist. uv: corner, -1..1 across, and -1..1 (halo) or 0..1 (mist) upwards.
// colour: halo: radius, strength, 0, -1, and its hue in the normal. Mist: half width, height, seed, strength

import bevy_pbr::render::mesh_view_bindings::{view, globals};
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::{position_world_to_clip, depth_ndc_to_view_z};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

struct Air {
    /// rgb: light of the mist, or of the lamps (cd/m2), w: how much there is of it
    light: vec4<f32>,
    /// rgb: what the mist adds towards the sun (cd/m2)
    gold: vec4<f32>,
    /// xyz: towards the sun
    to_sun: vec4<f32>,
}
@group(3) @binding(0) var<uniform> air: Air;
@group(3) @binding(1) var noise_map: texture_2d<f32>;
@group(3) @binding(2) var noise_sampler: sampler;

struct Corner {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) hue: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(5) data: vec4<f32>,
}
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) data: vec4<f32>,
    @location(2) world: vec3<f32>,
    /// How far the lamp itself is from the eye, along the view
    @location(3) depth: f32,
    @location(4) hue: vec3<f32>,
}

@vertex
fn vertex(in: Corner) -> Out {
    var out: Out;
    let halo = in.data.w < 0.0;
    // (the tail lamps move with their kart)
    let place = (mesh_functions::get_world_from_local(in.instance_index) * vec4(in.position, 1.0)).xyz;
    let to_eye = view.world_position - place;
    let far = max(length(to_eye), 0.01);
    var world = place;
    if halo {
        let side = normalize(cross(vec3(0.0, 1.0, 0.0), to_eye / far) + vec3(1e-5));
        let up = cross(to_eye / far, side);
        // Brought before the wall, which would cut it in two
        world += to_eye / far * min(in.data.x * 0.9, far * 0.5) + (side * in.uv.x + up * in.uv.y) * in.data.x * (1.0 - min(in.data.x * 0.9, far * 0.5) / far);
    } else {
        let flat_ = normalize(vec3(to_eye.x, 0.0, to_eye.z) + vec3(1e-5));
        world += vec3(flat_.z, 0.0, -flat_.x) * in.uv.x * in.data.x + vec3(0.0, in.uv.y * in.data.y, 0.0);
    }
    out.position = position_world_to_clip(world);
    out.uv = in.uv;
    out.data = in.data;
    out.world = world;
    out.depth = -(view.view_from_world * vec4(place, 1.0)).z;
    out.hue = in.hue;
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let ray = in.world - view.world_position;
    let far = length(ray);
    let ahead = ray / max(far, 0.001);
    var behind = 100000.0;
@if(DEPTH_PREPASS) {
    behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
}
    if in.data.w < 0.0 {
        let r = length(in.uv);
        if r >= 1.0 { discard; }
        // A bright heart, then a long tail that dies before the edge of the card
        let fall = (1.0 - r * r);
        let shape = (0.55 * exp(-r * r * 9.0) + 0.45 * exp(-r * 3.2)) * fall * fall;
        // What stands before the lamp hides it
        let free = smoothstep(-1.6, -0.35, behind - in.depth);
        let strength = shape * in.data.y * air.light.w * free * smoothstep(1.5, 5.0, far) * smoothstep(420.0, 240.0, far);
        if strength < 0.002 { discard; }
        return vec4(in.hue * air.light.rgb * strength * view.exposure, 0.0);
    }
    let here = -depth_ndc_to_view_z(in.position.z);
    // Two depths of the same noise that drift past each other: the bank never stops changing
    let seed = in.data.z * 17.0;
    let along = in.uv.x * in.data.x;
    let broad = textureSample(noise_map, noise_sampler, vec2(along / 62.0 + seed + globals.time * 0.0045, in.uv.y * 0.07 + seed * 0.37)).x;
    let fine = textureSample(noise_map, noise_sampler, vec2(along / 17.0 + seed * 1.7 - globals.time * 0.009, in.uv.y * in.data.y / 13.0 + seed)).y;
    let body = smoothstep(0.30, 0.72, broad * 0.62 + fine * 0.38);
    let edge = 1.0 - in.uv.x * in.uv.x;
    // It lies on the ground: thick at the foot, torn at the top
    let top = smoothstep(1.0, 0.18, in.uv.y + (0.5 - fine) * 0.5);
    var cover = edge * edge * top * smoothstep(0.0, 0.06, in.uv.y) * mix(0.30, 1.0, body) * in.data.w * air.light.w;
    cover *= smoothstep(7.0, 26.0, far) * smoothstep(330.0, 190.0, far) * saturate((behind - here) / 2.6);
    if cover < 0.004 { discard; }
    // Droplets send most of the light forward: gold towards the sun, pearl elsewhere
    let towards = max(dot(ahead, air.to_sun.xyz), 0.0);
    let glow = 0.06 + 0.94 * pow(towards, 3.5);
    let light = air.light.rgb * (0.86 + 0.28 * fine) + air.gold.rgb * glow * (0.55 + 0.45 * in.uv.y);
    return vec4(light * cover * view.exposure, cover);
}
