// The land, the embankments, the distant hills and every structure made of a raw material.
// Four layers of the texture arrays, weighted by the vertex colour and interlocked by their relief.

import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import package::gfx::shaders::common::{Climate, hash22, meadow_tint, tangent_normal, ripples, soak};

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{VertexOutput, FragmentOutput}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct GroundSettings {
    climate: Climate,
    layers: vec4<u32>,
    /// Repeats per metre of each layer
    scale: vec4<f32>,
    /// x: 1 when the vegetation tint applies, y: how much snow settles, z: ambient dirt streaks, w: light bouncing between the walls of a tunnel (cd/m2)
    options: vec4<f32>,
}

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;
@group(3) @binding(100) var albedo_maps: texture_2d_array<f32>;
@group(3) @binding(101) var albedo_sampler: sampler;
@group(3) @binding(102) var surface_maps: texture_2d_array<f32>;
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: GroundSettings;

struct Sampled {
    color: vec4<f32>,
    surface: vec4<f32>,
}

/// Samples a layer twice with random offsets, so that no repetition shows
fn sample_layer(layer: u32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, pick: f32) -> Sampled {
    let k = pick * 8.0;
    let a = floor(k);
    let f = smoothstep(0.25, 0.75, fract(k));
    let oa = hash22(vec2(a, 3.7));
    let ob = hash22(vec2(a + 1.0, 3.7));
    let ca = textureSampleGrad(albedo_maps, albedo_sampler, uv + oa, layer, dx, dy);
    let cb = textureSampleGrad(albedo_maps, albedo_sampler, uv + ob, layer, dx, dy);
    let w = smoothstep(0.2, 0.8, f - 0.35 * (ca.a - cb.a));
    var out: Sampled;
    out.color = mix(ca, cb, w);
    out.surface = mix(
        textureSampleGrad(surface_maps, albedo_sampler, uv + oa, layer, dx, dy),
        textureSampleGrad(surface_maps, albedo_sampler, uv + ob, layer, dx, dy),
        w,
    );
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let n = normalize(in.world_normal);
    let distance = length(view.world_position - p);
    let mip = exp2(view.mip_bias);

    // Projection: from above, or from the side that faces the surface on steep parts
    let an = abs(n);
    var uv = p.xz;
    var side = 0u;
    if an.y < 0.62 {
        if an.x > an.z { uv = p.zy; side = 1u; } else { uv = p.xy; side = 2u; }
    }
    let dx = dpdx(p) * mip;
    let dy = dpdy(p) * mip;
    var gx = dx.xz;
    var gy = dy.xz;
    if side == 1u { gx = dx.zy; gy = dy.zy; }
    if side == 2u { gx = dx.xy; gy = dy.xy; }

    let fine = textureSample(noise_map, noise_sampler, p.xz / 37.0);
    let broad = textureSample(noise_map, noise_sampler, p.xz / 260.0);
    let pick = textureSample(noise_map, noise_sampler, uv / 61.0).x;

    // Edges between grounds are broken up by the noise, then by the relief of each layer
    let raw = in.color / max(in.color.r + in.color.g + in.color.b + in.color.a, 0.001);
    var weights = raw * (0.55 + vec4(fine.x, 1.0 - fine.x, fine.y, fine.z) * 0.9);

    var layers: array<Sampled, 4>;
    var top = 0.0;
    for (var k = 0u; k < 4u; k++) {
        if weights[k] < 0.02 { weights[k] = 0.0; continue; }
        let s = settings.scale[k];
        layers[k] = sample_layer(settings.layers[k], uv * s, gx * s, gy * s, pick);
        // Bare rock: beds of stone on the cliffs, old weathered blocks on what lies flat
        if settings.layers[k] == 3u && side == 0u {
            let flat_ = smoothstep(0.66, 0.8, n.y + (fine.x - 0.5) * 0.16);
            if flat_ > 0.0 {
                let old = sample_layer(12u, uv * s * 1.6, gx * s * 1.6, gy * s * 1.6, pick);
                layers[k].color = mix(layers[k].color, old.color, flat_);
                layers[k].surface = mix(layers[k].surface, old.surface, flat_);
            }
        }
        // Far away, a larger version of the same material replaces the fine one
        let far = smoothstep(25.0, 120.0, distance) * 0.6;
        if far > 0.01 {
            let coarse = sample_layer(settings.layers[k], uv * s * 0.17, gx * s * 0.17, gy * s * 0.17, pick);
            layers[k].color = mix(layers[k].color, coarse.color, far);
            layers[k].surface = mix(layers[k].surface, coarse.surface, far);
        }
        weights[k] = weights[k] * 1.6 + layers[k].color.a * step(0.02, weights[k]);
        top = max(top, weights[k]);
    }
    var color = vec4(0.0);
    var surface = vec4(0.0);
    var total = 0.0;
    var vegetation = 0.0;
    for (var k = 0u; k < 4u; k++) {
        let w = max(weights[k] - top + 0.22, 0.0) * step(0.001, weights[k]);
        if w <= 0.0 { continue; }
        color += layers[k].color * w;
        surface += layers[k].surface * w;
        total += w;
        if k < 2u { vegetation += w; }
    }
    color /= max(total, 0.0001);
    surface /= max(total, 0.0001);
    vegetation = vegetation / max(total, 0.0001) * settings.options.x;

    var albedo = color.rgb * mix(vec3(0.86 + broad.z * 0.28), meadow_tint(fine, broad), vegetation);
    var rough = surface.b;
    var ao = surface.a;
    var tn = tangent_normal(surface);
    tn = normalize(vec3(tn.xy * mix(1.0, 0.45, smoothstep(30.0, 160.0, distance)), tn.z));

    // Rain: soaked ground, then standing water in the hollows of flat parts
    let climate = settings.climate;
    let wet = climate.ground.x;
    let porosity = mix(0.95, 0.55, vegetation);
    let hollow = smoothstep(0.62, 0.3, color.a + (1.0 - fine.y) * 0.35);
    let pool = climate.ground.z * hollow * smoothstep(0.985, 0.998, n.y) * (1.0 - vegetation * 0.7);
    albedo = soak(albedo, wet, porosity);
    rough = mix(rough, rough * mix(0.62, 0.8, vegetation), wet);
    rough = mix(rough, 0.06, pool);
    var rings = vec2(0.0);
    if climate.ground.w > 0.01 && pool > 0.05 && distance < 40.0 {
        rings = ripples(p.xz * 2.2, globals.time) * climate.ground.w * 0.25;
    }
    tn = normalize(mix(tn, vec3(rings, 1.0), pool));

    // Snow settles on what faces the sky, first in the hollows
    let settle = climate.ground.y * settings.options.y;
    var snow = 0.0;
    if settle > 0.001 {
        snow = smoothstep(0.0, 0.25, settle * 1.35 - (1.0 - smoothstep(0.55, 0.9, n.y)) - color.a * 0.35 - fine.x * 0.25);
        let s = sample_layer(7u, p.xz * 0.22, dx.xz * 0.22, dy.xz * 0.22, pick);
        albedo = mix(albedo, s.color.rgb, snow);
        rough = mix(rough, s.surface.b, snow);
        ao = mix(ao, s.surface.a, snow);
        tn = normalize(mix(tn, tangent_normal(s.surface), snow));
    }

    // Tangent frames of the three projections
    var world_n = n;
    if side == 0u {
        world_n = normalize(vec3(n.x + tn.x, n.y * tn.z, n.z + tn.y));
    } else if side == 1u {
        world_n = normalize(vec3(n.x * tn.z, n.y + tn.y, n.z + tn.x));
    } else {
        world_n = normalize(vec3(n.x + tn.x, n.y + tn.y, n.z * tn.z));
    }

    pbr_input.material.base_color = vec4(albedo, 1.0);
    pbr_input.material.perceptual_roughness = clamp(rough, 0.05, 1.0);
    pbr_input.material.metallic = 0.0;
    // Leaves and wet pores hide the grazing highlights that a flat plane would show
    pbr_input.material.reflectance = vec3(mix(mix(0.4, 0.18, vegetation), 0.5, max(pool, snow * 0.3)));
    // Deep in a tunnel (second weight of the concrete) the lamps and the walls replace the sky
    let deep = in.color.g * step(1.0, settings.options.w);
    pbr_input.diffuse_occlusion = vec3(ao * (1.0 - deep));
    pbr_input.specular_occlusion = 1.0 - deep;
    // The packed surface has no room for the line above: without this the sky would shine in the tunnel
    pbr_input.material.reflectance *= 1.0 - deep;
    pbr_input.material.emissive = vec4(albedo * ao * vec3(1.0, 0.9, 0.77) * settings.options.w * deep * view.exposure, 0.0);
    pbr_input.N = world_n;

@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
