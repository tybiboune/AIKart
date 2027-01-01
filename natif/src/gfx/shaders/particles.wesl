// Smoke, dust and spray: soft sheets eaten away by noise, lit by the sun and the sky, that fade where they
// meet the scenery. Sparks and flames use the same sheets with a colour far above white.
// uv: place in the sheet, uv_b: x seed (-1 for a spark, -2 and below for a flame), y age 0..1

import bevy_pbr::render::mesh_view_bindings::{view, lights};
import bevy_pbr::render::{pbr_types, pbr_functions};
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::view_transformations::depth_ndc_to_view_z;
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT;
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

struct ParticleSettings {
    /// x: 1 for light sources
    options: vec4<f32>,
}
@group(3) @binding(100) var noise_map: texture_2d<f32>;
@group(3) @binding(101) var noise_sampler: sampler;
@group(3) @binding(102) var<uniform> settings: ParticleSettings;
@group(3) @binding(103) var foam_map: texture_2d<f32>;
@group(3) @binding(104) var foam_sampler: sampler;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    let q = in.uv * 2.0 - 1.0;
    let r = length(q);
    let ember = settings.options.x > 0.5 && in.uv_b.x < -0.5;
    if r > 1.0 && !ember { discard; }
    let flame = ember && in.uv_b.x < -1.5;
    let age = in.uv_b.y;
    let glow = settings.options.x;
    // Each puff is turned its own way, and unfolds as it ages
    let a = in.uv_b.x * 6.283 + age * (in.uv_b.x - 0.5) * 1.6;
    let turned = vec2(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a)) * (1.0 - age * 0.22);
    let n = textureSample(noise_map, noise_sampler, turned * 0.14 + vec2(in.uv_b.x, in.uv_b.x * 3.7) + age * 0.05);
    let curl = textureSample(noise_map, noise_sampler, turned * 0.43 + n.xy * 0.18 + vec2(in.uv_b.x * 5.1, in.uv_b.x));
    let puff = n.x * 0.55 + curl.y * 0.45;
    let body = (1.0 - r * r) * 1.3 - (1.0 - puff) * (0.95 + age * 0.6);
    var alpha = smoothstep(0.0, 0.62, body);
    if in.uv_b.x >= 2.0 {
        // A splash from the plate: upright, one in two seen in a mirror, torn by the noise as it falls back
        let cell = floor(in.uv_b.x - 2.0);
        let own = fract(in.uv_b.x);
        var at = in.uv;
        if own > 0.5 { at.x = 1.0 - at.x; }
        let uv = (vec2(cell % 4.0, floor(cell / 4.0)) + clamp(at, vec2(0.02), vec2(0.98))) * 0.25;
        let sheet = textureSampleGrad(foam_map, foam_sampler, uv, dpdx(in.uv) * 0.25, dpdy(in.uv) * 0.25);
        alpha = sheet.a * smoothstep(1.02, 0.80, r) * smoothstep(age * 0.9 - 0.25, age * 0.9 + 0.25, curl.y + 0.15) * (1.0 - age * age);
    }
    var heat = in.color.rgb;
    if flame {
        // A tongue of fire: blue where it leaves the pipe, white hot inside, torn into orange shreds at its tip
        let f = saturate((1.0 - q.y) * 0.5);
        let seed = in.uv_b.x;
        let lick = textureSample(noise_map, noise_sampler, vec2(q.x * 0.10 + seed * 3.1, f * 0.30 - age)).xy;
        let shred = textureSample(noise_map, noise_sampler, vec2(q.x * 0.32 - seed, f * 0.62 - age * 2.0)).y;
        let x = q.x + (lick.x - 0.5) * 1.5 * f;
        let wide = 0.10 + 0.62 * sqrt(f) * pow(1.0 - f, 0.75) * (0.7 + lick.y * 0.7);
        let d = abs(x) / wide;
        let core = exp(-d * d * 4.5) * (1.0 - f * 0.8);
        alpha = smoothstep(1.0, 0.25, d) * smoothstep(0.0, 0.03, f) * pow(1.0 - f, 0.6) * mix(1.0, smoothstep(0.30, 0.62, shred), smoothstep(0.25, 0.85, f));
        heat *= mix(vec3(0.62, 0.13, 0.010), vec3(1.25, 0.78, 0.30), core);
        heat += in.color.rgb * vec3(0.06, 0.22, 0.75) * smoothstep(0.26, 0.02, f);
    } else if ember {
        // A grain of hot metal: a white thread, a halo that dies at once, a tail that cools
        let taper = saturate(1.0 - q.y * q.y);
        let thread = exp(-q.x * q.x * 18.0);
        alpha = (thread + 0.16 * exp(-abs(q.x) * 5.0) * (1.0 - abs(q.x))) * taper * taper;
        heat = mix(heat * vec3(1.0, 0.72, 0.5), vec3(dot(heat, vec3(0.5))) + heat, thread * taper * (1.0 - age));
    } else if glow > 0.5 { alpha = pow(1.0 - r, 1.8); }
    var soft = 1.0;
@if(DEPTH_PREPASS) {
    let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
    let here = -depth_ndc_to_view_z(in.position.z);
    // A puff that brushes a tyre must not veil it: it only shows where there is room behind it
    soft = smoothstep(mix(0.25, 0.0, glow), mix(1.9, 0.14, glow), behind - here) * saturate((here - mix(1.2, 0.3, glow)) / mix(3.5, 1.2, glow));
}
    alpha *= in.color.a * soft;
    if glow > 0.5 {
        out.color = vec4(heat * alpha * view.exposure, 0.0);
        return out;
    }
    var pbr_input = pbr_types::pbr_input_new();
    pbr_input.flags = mesh[in.instance_index].flags;
    // What leaves a chimney is given twice as bright: it rises in the sun, above all that casts a shadow
    let aloft = in.color.g > 1.05;
    // So is the powder of the snow, brighter still: it shines like the ground it comes from
    let powder = in.color.b > 1.95;
    if aloft { pbr_input.flags &= ~MESH_FLAGS_SHADOW_RECEIVER_BIT; }
    pbr_input.frag_coord = in.position;
    pbr_input.world_position = in.world_position;
    pbr_input.is_orthographic = false;
    pbr_input.V = pbr_functions::calculate_view(in.world_position, false);
    // A puff is round, and light enters it: its normal leans towards the sun
    let right = view.world_from_view[0].xyz;
    let up = view.world_from_view[1].xyz;
    let sun = lights.directional_lights[0].direction_to_light;
    let bulge = normalize(right * q.x - up * q.y + pbr_input.V * 0.7 + vec3(n.z - 0.5, n.y - 0.5, n.x - 0.5));
    pbr_input.N = normalize(bulge + sun * 0.9);
    pbr_input.world_normal = pbr_input.N;
    pbr_input.material.base_color = vec4(in.color.rgb * select(1.0, 0.5, aloft), alpha);
    pbr_input.material.perceptual_roughness = 1.0;
    pbr_input.material.reflectance = vec3(0.0);
    pbr_input.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_BLEND | pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    out.color = pbr_functions::apply_pbr_lighting(pbr_input);
    // Smoke caught in the headlamps stays smoke: bright, but never a white hole
    let most = max(out.color.r, max(out.color.g, out.color.b));
    let held = select(1.0 + max(most - 0.45, 0.0) / 0.55, 1.0 + max(most - 0.80, 0.0) / 1.4, powder);
    out.color = vec4(out.color.rgb / held * alpha, alpha);
    return out;
}
