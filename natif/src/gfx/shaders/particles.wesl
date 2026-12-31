// Smoke, dust and spray: soft sheets eaten away by noise, lit by the sun and the sky, that fade where they
// meet the scenery. Sparks and flames use the same sheets with a colour far above white.
// uv: place in the sheet, uv_b: x seed, y age 0..1

import bevy_pbr::render::mesh_view_bindings::{view, lights};
import bevy_pbr::render::{pbr_types, pbr_functions};
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::view_transformations::depth_ndc_to_view_z;
import bevy_pbr::render::mesh_bindings::mesh;
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

struct ParticleSettings {
    /// x: 1 for light sources
    options: vec4<f32>,
}
@group(3) @binding(100) var noise_map: texture_2d<f32>;
@group(3) @binding(101) var noise_sampler: sampler;
@group(3) @binding(102) var<uniform> settings: ParticleSettings;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    let q = in.uv * 2.0 - 1.0;
    let r = length(q);
    let ember = settings.options.x > 0.5 && in.uv_b.x < -0.5;
    if r > 1.0 && !ember { discard; }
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
    var heat = in.color.rgb;
    if ember {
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
    soft = saturate((behind - here) / mix(0.6, 0.12, glow)) * saturate((here - mix(1.2, 0.3, glow)) / mix(3.5, 1.2, glow));
}
    alpha *= in.color.a * soft;
    if glow > 0.5 {
        out.color = vec4(heat * alpha * view.exposure, 0.0);
        return out;
    }
    var pbr_input = pbr_types::pbr_input_new();
    pbr_input.flags = mesh[in.instance_index].flags;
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
    pbr_input.material.base_color = vec4(in.color.rgb, alpha);
    pbr_input.material.perceptual_roughness = 1.0;
    pbr_input.material.reflectance = vec3(0.0);
    pbr_input.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_BLEND | pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    out.color = pbr_functions::apply_pbr_lighting(pbr_input);
    out.color = vec4(out.color.rgb * alpha, alpha);
    return out;
}
