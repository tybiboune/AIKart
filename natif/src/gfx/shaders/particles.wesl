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
    if r > 1.0 { discard; }
    let age = in.uv_b.y;
    let glow = settings.options.x;
    let n = textureSample(noise_map, noise_sampler, in.uv * 0.23 + vec2(in.uv_b.x, in.uv_b.x * 3.7) + age * 0.05);
    let puff = n.x * 0.7 + n.y * 0.3;
    var alpha = smoothstep(1.0, 0.15, r + (0.5 - puff) * 1.1);
    alpha *= mix(1.0, smoothstep(age - 0.25, age + 0.25, puff + 0.25), 0.8);
    if glow > 0.5 { alpha = pow(1.0 - r, 1.8); }
    var soft = 1.0;
@if(DEPTH_PREPASS) {
    let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
    let here = -depth_ndc_to_view_z(in.position.z);
    soft = saturate((behind - here) / mix(0.6, 0.12, glow)) * saturate((here - 0.3) / 1.2);
}
    alpha *= in.color.a * soft;
    if glow > 0.5 {
        out.color = vec4(in.color.rgb * alpha * view.exposure, 0.0);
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
