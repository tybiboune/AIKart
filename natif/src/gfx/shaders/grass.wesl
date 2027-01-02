// Blades of grass. One mesh of a few thousand blades is laid on tiles around the camera; each blade finds
// its own place, height and bend here, from the maps of the land. Nothing is uploaded per blade.
// position.x: across the blade (-1..1), position.y: along it (0..1)
// uv: root of the blade in the tile (metres); colour: four random numbers

import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::mesh_bindings::mesh;
import package::gfx::shaders::common::{Climate, blooming, meadow_tint};

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct GrassSettings {
    climate: Climate,
    /// x: side of the land in metres, y: side of a tile, z: blade width factor, w: distance at which it ends
    land: vec4<f32>,
    /// xyz: position of a kart that flattens the grass, w: its speed
    karts: array<vec4<f32>, 8>,
}

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;
@group(3) @binding(100) var height_map: texture_2d<f32>;
@group(3) @binding(101) var land_sampler: sampler;
@group(3) @binding(102) var growth_map: texture_2d<f32>;
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: GrassSettings;
@group(3) @binding(106) var contact_map: texture_2d<f32>;
@group(3) @binding(107) var contact_sampler: sampler;

struct Blade {
    pos: vec3<f32>,
    normal: vec3<f32>,
    tint: vec3<f32>,
    keep: f32,
}

/// Height on the triangles of the terrain, not between them: blades never float
fn land_height(p: vec2<f32>) -> f32 {
    let cells = f32(textureDimensions(height_map).x - 1u);
    let g = clamp((p / settings.land.x + 0.5) * cells, vec2(0.0), vec2(cells - 0.001));
    let i = vec2<i32>(floor(g));
    let f = fract(g);
    let h10 = textureLoad(height_map, i + vec2(1, 0), 0).r;
    let h01 = textureLoad(height_map, i + vec2(0, 1), 0).r;
    if f.x + f.y <= 1.0 {
        let h00 = textureLoad(height_map, i, 0).r;
        return h00 + (h10 - h00) * f.x + (h01 - h00) * f.y;
    }
    let h11 = textureLoad(height_map, i + vec2(1, 1), 0).r;
    return h11 + (h01 - h11) * (1.0 - f.x) + (h10 - h11) * (1.0 - f.y);
}

fn grow(origin: vec3<f32>, local: vec2<f32>, uv: vec2<f32>, random: vec4<f32>, time: f32) -> Blade {
    var out: Blade;
    let root = origin.xz + uv;
    let land_uv = root / settings.land.x + 0.5;
    let growth = textureSampleLevel(growth_map, land_sampler, land_uv, 0.0);
    let fine = textureSampleLevel(noise_map, noise_sampler, root / 37.0, 0.0);
    let broad = textureSampleLevel(noise_map, noise_sampler, root / 260.0, 0.0);
    let distance = length(view.world_position.xz - root);

    // Thinned out with distance, each blade at its own moment; those that stay get wider
    let reach = settings.land.w;
    let fade = 1.0 - smoothstep(reach * 0.55, reach, distance + (random.x - 0.5) * reach * 0.35);
    let dense = step(random.y, growth.r * 1.15);
    // Tufts and hollows a few steps wide, or the meadow is a carpet
    let tuft = textureSampleLevel(noise_map, noise_sampler, root / 11.0, 0.0);
    let tall = saturate(growth.g + (smoothstep(0.32, 0.68, tuft.x) - 0.45) * 0.75 * smoothstep(0.12, 0.40, growth.g));
    let clump = 0.55 + fine.y * 0.9;
    var height = mix(0.11, 0.70, tall * tall * 0.6 + tall * 0.4) * clump * (0.65 + random.z * 0.7) * fade * dense;
    // Under deep snow only a few tall stems come through
    height *= 1.0 - settings.climate.ground.y * mix(1.0, 0.45, step(0.965, random.x) * tall);
    // Some stems carry a flower
    let bloom = blooming(textureSampleLevel(noise_map, noise_sampler, root / 83.0 + 0.19, 0.0), settings.climate.season);
    let flower = step(1.0 - 0.34 * bloom.w * smoothstep(4.0, 16.0, distance + random.w * 6.0), fract(random.x * 17.31 + random.z * 5.7)) * (1.0 - settings.climate.ground.y) * step(0.66 + random.w * 0.28, growth.r);
    height *= 1.0 + 0.12 * flower;
    out.keep = height;

    let h = land_height(root) + growth.b * 16.0 - 0.02;
    let angle = random.w * 6.2831853;
    let facing = vec2(cos(angle), sin(angle));
    let t = local.y;

    // Gusts travel across the meadow; each blade also shivers on its own
    let wind = settings.climate.wind.xy;
    let force = length(wind);
    let along = wind / max(force, 0.001);
    let gust = textureSampleLevel(noise_map, noise_sampler, root / 55.0 - along * time * 0.055, 0.0).x;
    let wave = smoothstep(0.35, 0.75, gust);
    let shiver = sin(time * (3.5 + random.z * 3.0) + random.x * 40.0) * 0.06;
    var lean = facing * (0.25 + random.x * 0.5) + along * (0.12 + wave * 0.75) * min(force, 2.6) + facing.yx * shiver * force;
    // A flower stands straighter than the blades around it
    lean *= 1.0 - 0.55 * flower;

    // Pressed down and blown aside by the karts
    for (var k = 0; k < 8; k++) {
        let away = root - settings.karts[k].xz;
        let d = length(away);
        let near = 1.0 - smoothstep(0.7, 2.6, d);
        if near > 0.0 && abs(settings.karts[k].y - h) < 2.5 {
            lean += away / max(d, 0.1) * near * (1.2 + settings.karts[k].w * 0.06);
            height *= 1.0 - near * 0.55;
        }
    }

    // The blade is a parabola: it bends more towards the tip, and keeps its length
    let bend = lean * height * t * t;
    let drop = min(dot(lean, lean) * 0.32, 0.72) * height * t * t;
    let far = saturate(distance / reach);
    let width = settings.land.z * (0.7 + random.y * 0.6) * (1.0 + far * 2.6) * (1.0 - pow(t, 2.2) * 0.92 * (1.0 - flower)) * (1.0 + flower * 1.35 * smoothstep(0.72, 0.80, t) * (1.0 - 0.55 * smoothstep(0.82, 1.0, t)));
    let side = vec2(-facing.y, facing.x);
    out.pos = vec3(root.x + bend.x + side.x * local.x * width, h + height * t - drop, root.y + bend.y + side.y * local.x * width);

    let n = normalize(vec3(facing.x, 0.0, facing.y) * 0.65 + vec3(side.x, 0.0, side.y) * local.x * 0.55 + vec3(0.0, 0.8, 0.0) + vec3(lean.x, 0.0, lean.y) * 0.2);
    // Seen from afar the meadow is lit as one surface
    out.normal = normalize(mix(n, vec3(0.0, 1.0, 0.0), 0.35 + far * 0.5));

    let dry = step(0.86 - tall * 0.12 - settings.climate.season.x * 0.16 - settings.climate.season.y * 0.30, random.x);
    let green = mix(vec3(0.045, 0.105, 0.012), vec3(0.115, 0.195, 0.028), random.z * 0.6 + tall * 0.35);
    let straw = vec3(0.34, 0.265, 0.11);
    var tint = mix(green, straw, dry * 0.8) * meadow_tint(fine, broad, settings.climate.season);
    // Seed heads on the tall ones
    tint = mix(tint, vec3(0.36, 0.28, 0.13), smoothstep(0.75, 1.0, t) * tall * step(0.5, random.y) * 0.75);
    // The foot is dark where the grass is thick, not where a few blades stand in the gravel
    tint *= mix(mix(0.80, 0.44, smoothstep(0.35, 0.90, growth.r)), 1.18, t) * mix(0.80, 1.16, tuft.z);
    
    tint = mix(tint, bloom.rgb * 0.95, flower * smoothstep(0.74, 0.82, t));
    tint = mix(tint, vec3(0.75, 0.79, 0.85), settings.climate.ground.y * smoothstep(0.3, 0.9, t) * 0.85);
    out.tint = tint;
    return out;
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    let origin = world_from_local[3].xyz;
    let blade = grow(origin, v.position.xy, v.uv, v.color, globals.time);
    var world = blade.pos;
    if blade.keep < 0.015 { world = vec3(0.0, -1000.0, 0.0); }
    out.world_position = vec4(world, 1.0);
    out.position = position_world_to_clip(world);
    out.uv = v.position.xy;
    out.color = vec4(blade.tint, v.position.y);
@if(!PREPASS_PIPELINE)
    out.world_normal = blade.normal;
@if(PREPASS_PIPELINE && NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = blade.normal;
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
    let before = grow(origin, v.position.xy, v.uv, v.color, globals.time - globals.delta_time);
    out.previous_world_position = vec4(select(before.pos, world, blade.keep < 0.015), 1.0);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = 0;
    return out;
}

@if(!PREPASS_PIPELINE || DEFERRED_PREPASS)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_types::pbr_input_new();
    let wet = settings.climate.ground.x;
    pbr_input.flags = mesh[in.instance_index].flags;
    pbr_input.frag_coord = in.position;
    pbr_input.world_position = in.world_position;
    pbr_input.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr_input.V = pbr_functions::calculate_view(in.world_position, pbr_input.is_orthographic);
    var n = normalize(in.world_normal);
    n = normalize(n + pbr_input.V * max(0.25 - dot(n, pbr_input.V), 0.0));
    pbr_input.world_normal = n;
    pbr_input.N = n;
    // At the foot of a wall or of a trunk the blades are dark too, less so at their tips
    let shelter = mix(textureSampleLevel(contact_map, contact_sampler, in.world_position.xz * settings.climate.season.z + 0.5, 0.0).x, 1.0, max(0.35 * saturate(in.color.a), 0.45 * smoothstep(6.0, 20.0, distance(view.world_position, in.world_position.xyz))));
    pbr_input.material.base_color = vec4(in.color.rgb * (1.0 - wet * 0.3) * mix(0.45, 1.0, smoothstep(0.25, 1.0, shelter)), 1.0);
    pbr_input.material.perceptual_roughness = mix(0.62, 0.36, wet);
    pbr_input.material.reflectance = vec3(0.2);
    pbr_input.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE | pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr_input.diffuse_occlusion = vec3(mix(0.52, 1.0, smoothstep(0.0, 0.7, in.color.a)));
    pbr_input.specular_occlusion = smoothstep(0.1, 0.9, in.color.a);
    pbr_input.material.emissive = vec4(in.color.rgb * 1300.0 * saturate(in.color.a) * settings.climate.sun.w * (1.0 - settings.climate.wind.w) * view.exposure, 0.0);
@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
