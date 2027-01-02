// Leaves and branches: the card is lit like the round crown it belongs to, sways with the wind,
// and lets the light through. colour.r: how freely the vertex moves, colour.g: shade inside the crown,
// colour.b: phase, colour.a: bark (0) or leaf (1)

import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::{pbr_types, pbr_functions};
import bevy_pbr::render::mesh_bindings::mesh;
import package::gfx::shaders::common::{Climate, hash21, tangent_normal};
// Bark: colour.b is the moss that grows on it

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{Vertex, VertexOutput, decompress_vertex}, deferred::functions::deferred_output};
@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
import bevy_pbr::prepass::io::FragmentOutput;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct FoliageSettings {
    climate: Climate,
    /// rgb: tint, w: 1 for the bark texture
    tint: vec4<f32>,
}
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;
@group(3) @binding(100) var color_map: texture_2d<f32>;
@group(3) @binding(101) var color_sampler: sampler;
@group(3) @binding(102) var surface_map: texture_2d<f32>;
@group(3) @binding(103) var<uniform> settings: FoliageSettings;
@group(3) @binding(104) var mossy_map: texture_2d<f32>;

/// Smooth noise from 0 to 1
fn value2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x), mix(hash21(i + vec2(0.0, 1.0)), hash21(i + 1.0), u.x), u.y);
}

/// One level of detail gives way to the next. The grid of the engine is always the same and shows on the leaves:
/// here the draw changes with every picture, and the smoothing over time turns it into a true transparency
/// Leaves come and go whole, or the crown would be a cloud of dots for as long as the change lasts. The newcomer is
/// complete before the other one starts to leave.
fn melt(at: vec2<f32>, dither: i32, leaves: f32) {
    if dither == 0 { return; }
    if dither <= -16 || dither >= 16 { discard; }
    let gone = f32(abs(dither)) / 16.0 * 2.0 - 1.0;
    if gone <= 0.0 { return; }
    let dots_ = fract(52.9829189 * fract(dot(floor(at), vec2(0.06711056, 0.00583715))) + f32(globals.frame_count % 32u) * 0.61803399);
    if select(dots_, leaves, leaves >= 0.0) < gone { discard; }
}

fn sway(world: vec3<f32>, origin: vec3<f32>, data: vec4<f32>, time: f32) -> vec3<f32> {
    // Distant trees melted together stand still
    if abs(data.a) > 1.5 { return world; }
    let wind = settings.climate.wind.xy;
    let force = length(wind);
    let along = wind / max(force, 0.001);
    let height = max(world.y - origin.y, 0.0);
    let phase = origin.x * 0.13 + origin.z * 0.17;
    // The whole tree leans and swings, the branches bob, the leaves flutter
    let trunk = (sin(time * 0.9 + phase) * 0.5 + sin(time * 1.7 + phase * 2.3) * 0.25 + 0.5) * force * 0.0016 * height * height;
    let branch = sin(time * 2.1 + data.b * 6.28 + phase) * 0.055 * force * data.r;
    let flutter = sin(time * 7.3 + data.b * 47.0 + world.x * 3.0) * 0.022 * force * data.r * data.a;
    return world + vec3(along.x * trunk + flutter, branch - trunk * 0.08, along.y * trunk + flutter * 0.7);
}

/// Where a corner of a picture goes when the picture faces the eye: a spray seen from its side is a smear of leaves.
/// `card`: see `Shape::turning`; the free corners (colour.r) are those of its top
@if(VERTEX_UVS_B)
fn faced(still: vec3<f32>, world_from_local: mat4x4<f32>, data: vec4<f32>, card: vec2<f32>) -> vec3<f32> {
    if card.y == 0.0 || abs(data.a) > 1.5 || view.clip_from_view[3][3] > 0.5 { return still; }
    let code = u32(card.x + 0.5);
    let flat = vec2(f32(code & 4095u), f32(code >> 12u)) / 4095.0 * 2.0 - 1.0;
    var d = vec3(flat.x, 1.0 - abs(flat.x) - abs(flat.y), flat.y);
    if d.y < 0.0 { d = vec3((1.0 - abs(flat.y)) * select(-1.0, 1.0, flat.x >= 0.0), d.y, (1.0 - abs(flat.x)) * select(-1.0, 1.0, flat.y >= 0.0)); }
    let kind = u32(abs(card.y) / 32.0);
    let upright = kind == 1u;
    let size = abs(card.y) - f32(kind) * 32.0;
    let m = mat3x3(world_from_local[0].xyz, world_from_local[1].xyz, world_from_local[2].xyz);
    let middle = still + m * (normalize(d) * size * select(0.70711, 0.55902, kind > 1u));
    let high_ = select(-0.5, 0.5, data.r > 0.5) * size * length(m[1]);
    if kind == 3u {
        let level_ = normalize(vec3(view.world_position.x - middle.x, 0.0, view.world_position.z - middle.z) + vec3(0.0001, 0.0, 0.0));
        return middle + cross(vec3(0.0, 1.0, 0.0), level_) * sign(card.y) * 0.25 * size * length(m[0]) + normalize(m[1]) * high_;
    }
    if kind == 2u {
        // From the trunk to its tip: shorter when it comes towards the eye, but never a splinter
        let to = normalize(view.world_position - middle);
        let out_ = normalize(vec3(middle.x - world_from_local[3].x, 0.0, middle.z - world_from_local[3].z) + vec3(0.0001, 0.0, 0.0));
        let flat_ = out_ - to * dot(out_, to);
        let seen = length(flat_);
        let along = normalize(flat_ + cross(vec3(0.0, 1.0, 0.0), to) * 0.02);
        var above = cross(to, along);
        above *= select(-1.0, 1.0, above.y >= 0.0);
        // It sags under its weight, each in its own measure (see `bough`)
        let fall = vec2(cos(0.05 + 0.5 * data.b), sin(0.05 + 0.5 * data.b));
        let reach = along * fall.x - above * fall.y * max(seen, 0.55);
        return middle + reach * sign(card.y) * 0.5 * size * length(m[0]) * max(seen, 0.55) + (above * fall.x + along * fall.y) * high_ * 0.5;
    }
    // No two of them are quite parallel, or the crown would be a stack of sheets
    let turn = data.b * 31.4;
    let eye = normalize(normalize(view.world_position - middle) + vec3(sin(turn), 0.4 * sin(turn * 1.7), cos(turn)) * 0.26);
    let away = normalize(middle.xz - world_from_local[3].xz + vec2(0.001, 0.0));
    let roll = (fract(data.b * 91.7) - 0.5) * select(1.5, 0.30, upright);
    let high = vec3(0.0, 1.0, 0.0) + vec3(away.x, 0.0, away.y) * select(0.75, select(0.10, 0.62, settings.tint.w < -0.5 || settings.tint.w > 0.2), upright) + vec3(-away.y, 0.0, away.x) * roll;
    let up = normalize(high - eye * dot(high, eye) + vec3(0.001, 0.0, 0.0007));
    let side = cross(up, eye);
    return middle + (side * sign(card.y) + up * select(-1.0, 1.0, data.r > 0.5)) * 0.5 * size * length(m[1]);
}

/// A whole tree painted on one card is lit as the round thing it stands for
@if(VERTEX_UVS_B)
fn rounded(normal: vec3<f32>, world: vec3<f32>, origin: vec3<f32>, data: vec4<f32>, card: vec2<f32>) -> vec3<f32> {
    if abs(card.y) < 96.0 || abs(data.a) > 1.5 || view.clip_from_view[3][3] > 0.5 { return normal; }
    let level_ = normalize(vec3(view.world_position.x - origin.x, 0.0, view.world_position.z - origin.z) + vec3(0.0001, 0.0, 0.0));
    return normalize(level_ * 0.55 + cross(vec3(0.0, 1.0, 0.0), level_) * sign(card.y) * 0.8 + vec3(0.0, 0.45, 0.0));
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    let origin = world_from_local[3].xyz;
    var still = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(v.position, 1.0)).xyz;
@if(VERTEX_UVS_B)
    still = faced(still, world_from_local, v.color, v.uv_b);
    var world = sway(still, origin, v.color, globals.time);
@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
    if settings.tint.w > 0.5 && settings.climate.ground.y < 0.5 && abs(v.color.a) < 1.5 {
        // Alone on the road the shade of a limb is a black hook that nothing explains: only the foot of the trunk
        // casts one, it thins out to nothing where the crown begins, and the leaves give the rest
        let off = world.xz - origin.xz;
        let most = 1.1 * (1.0 - smoothstep(2.2, 5.2, world.y - origin.y));
        world = vec3(origin.x + off.x * min(1.0, most / max(length(off), 0.01)), world.y, origin.z + off.y * min(1.0, most / max(length(off), 0.01)));
    }
    out.world_position = vec4(world, 1.0);
    out.position = position_world_to_clip(world);
    out.uv = v.uv;
    out.color = v.color;
@if(!PREPASS_PIPELINE)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, vertex_in.instance_index);
@if(PREPASS_PIPELINE && NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, vertex_in.instance_index);
@if(VERTEX_UVS_B && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_normal = rounded(out.world_normal, world, origin, v.color, v.uv_b);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4(sway(still, origin, v.color, globals.time - globals.delta_time), 1.0);
@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
    if settings.tint.w < 0.5 {
        // Gaps in the crowns line up with the sun from their top to the ground:
        // it falls in spots on the road, and in shafts through the air
        let sun = settings.climate.sun.xyz;
        let across = normalize(vec3(sun.z + 0.0001, 0.0, -sun.x));
        let p = vec2(dot(world, across), dot(world, cross(sun, across)));
        let gap = value2(p * 0.23) * 0.68 + value2(p * 0.61 + 17.0) * 0.32;
        out.color.a = 0.5 + (gap - 0.53) * 9.0;
        // Half of the sprays are enough to draw the shade of a tree
        if fract(v.color.b * 7.31) < 0.50 { out.position = vec4(2.0, 2.0, 2.0, 1.0); }
    }
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex_in.instance_index, world_from_local[3]);
    return out;
}

@if(!PREPASS_PIPELINE || PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    melt(in.position.xy, in.visibility_range_dither, select(-1.0, 0.04 + 0.92 * value2(in.uv * 31.0), settings.tint.w < 0.5));
    // Sharp close to the eye. Further on the leaves gather in clusters with a clean outline: one by one they would
    // be smaller than a pixel, and the crown a cloud of dots
    let off = distance(view.world_position, in.world_position.xyz);
    // Snow modelled on the boughs: no picture, no holes
    let solid = settings.tint.w < -0.5 && in.uv.x > 1.5;
    var texel = textureSampleBias(color_map, color_sampler, in.uv, view.mip_bias - 0.4 + 1.0 * smoothstep(18.0, 75.0, off));
@if(!PREPASS_PIPELINE || DEFERRED_PREPASS) {
    // A spray seen on its edge is a smear of stretched leaves: it melts away, and lets the sky through the crown
    if settings.tint.w < 0.35 && !solid {
        let across = normalize(cross(dpdx(in.world_position.xyz), dpdy(in.world_position.xyz)));
        let close = smoothstep(16.0, 8.0, off);
        let open = smoothstep(0.10 + 0.16 * close, 0.40 + 0.18 * close, abs(dot(across, normalize(view.world_position - in.world_position.xyz)))) + smoothstep(40.0, 80.0, off);
        // whole leaves at a time, with a clean edge, never pixel by pixel
        let draw = 0.12 + 0.76 * value2(in.uv * 46.0 + in.color.g * 3.0);
        if open < draw { discard; }
        // A bough that comes into the face of the driver draws aside (the sun, that looks without perspective, still sees it)
        if view.clip_from_view[3][3] < 0.5 && smoothstep(2.4, 6.0, off) < draw { discard; }
    }
}
    // A painted figure seen from its edge is a splinter: nothing is better
    if abs(settings.tint.w - 0.4) < 0.02 {
        let across = normalize(cross(dpdx(in.world_position.xyz), dpdy(in.world_position.xyz)));
        if abs(dot(across, normalize(view.world_position - in.world_position.xyz))) < 0.24 { discard; }
    }
    if solid { texel = vec4(0.86, 0.89, 0.93, 1.0); }
    // The smaller versions of the picture lose the tips of the leaves: the crown would turn to lace with the distance
    if settings.tint.w < 0.5 && texel.a < mix(0.5, 0.30, smoothstep(12.0, 60.0, off) * step(settings.tint.w, 0.35)) { discard; }

@if(PREPASS_PIPELINE && !DEFERRED_PREPASS) {
    var out: FragmentOutput;
@if(NORMAL_PREPASS)
    out.normal = vec4(in.world_normal * 0.5 + 0.5, 1.0);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
    return out;
}
@if(!PREPASS_PIPELINE || DEFERRED_PREPASS) {
    let surface = textureSample(surface_map, color_sampler, in.uv);
    var mossy = vec4(0.0);
    if settings.tint.w > 0.5 { mossy = textureSampleBias(mossy_map, color_sampler, in.uv, view.mip_bias); }
    let climate = settings.climate;
    var pbr_input = pbr_types::pbr_input_new();
    pbr_input.flags = mesh[in.instance_index].flags;
    pbr_input.frag_coord = in.position;
    pbr_input.world_position = in.world_position;
    pbr_input.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr_input.V = pbr_functions::calculate_view(in.world_position, pbr_input.is_orthographic);
    var n = normalize(in.world_normal);
    // Relief of the leaf, in a frame built from the derivatives
    let q1 = dpdx(in.world_position.xyz);
    let q2 = dpdy(in.world_position.xyz);
    let st1 = dpdx(in.uv);
    let st2 = dpdy(in.uv);
    let t = normalize(q1 * st2.y - q2 * st1.y + vec3(0.00001));
    let b = normalize(cross(n, t));
    let tn = tangent_normal(surface);
    // The furrows of the bark are deep
    let carve = select(0.8, 1.35, settings.tint.w > 0.5);
    n = normalize(t * tn.x * carve + b * tn.y * carve + n * tn.z);

    // A card seen from behind its normal would mirror the whole sky: turn it back to the eye
    n = normalize(n + pbr_input.V * max(0.25 - dot(n, pbr_input.V), 0.0));

    var behind = 0.0;
    // Each tree its own shade
    let origin = mesh_functions::get_world_from_local(in.instance_index)[3].xyz;
    var shade = min(floor(vec2(hash21(floor(origin.xz * 3.0)), hash21(floor(origin.zx * 5.0) + 9.0)) * 8.0), vec2(7.0));
    // Melted into a tile, it brought its shade along
    if abs(in.color.a) > 1.5 {
        let k = round(abs(in.color.a)) - 2.0;
        shade = vec2(k % 8.0, floor(k / 8.0));
    }
    let own = shade.x / 7.0;
    let warm = shade.y / 7.0;
    var color = texel.rgb * settings.tint.rgb * (0.78 + own * 0.42);
    // Moss on the foot of the trunk, first in the furrows and on the side of the shade
    if settings.tint.w > 0.5 {
        color *= mix(0.44, 1.14, smoothstep(0.25, 0.70, texel.a));
        // An old trunk is not of one tone: damp runs, weathered sides, and the dark of the earth at its foot
        let around = in.world_position.x * 0.9 - in.world_position.z * 1.1;
        let aged = value2(vec2(around * 1.9, in.world_position.y * 0.42) + own * 17.0) * 0.6 + value2(vec2(around * 4.3, in.world_position.y * 0.95) + warm * 23.0) * 0.4;
        color *= mix(vec3(0.58, 0.62, 0.60), vec3(1.16, 1.12, 1.06), smoothstep(0.28, 0.70, aged));
        color *= 1.0 - 0.46 * smoothstep(0.35, 1.0, in.color.b);
        // Old bark is brown and deep, even in the sun; that of a birch stays white
        color *= mix(vec3(0.62, 0.585, 0.565), vec3(1.0), smoothstep(0.34, 0.56, dot(texel.rgb, vec3(0.3, 0.6, 0.1))));
        let spots = value2(vec2(in.world_position.x + in.world_position.z, in.world_position.y) * 1.7);
        let north = 0.5 - 0.5 * dot(normalize(in.world_normal.xz + vec2(0.0001)), normalize(climate.sun.xz + vec2(0.0001)));
        let moss = smoothstep(0.27, 0.66, in.color.b * (0.65 + 0.45 * north) + spots * 0.35 + max(n.y, 0.0) * 0.35 - 0.08) * (1.0 - climate.ground.y * 0.92);
        // It thins out upwards, and lets the bark show between its patches
        let torn = value2(vec2(in.world_position.x - in.world_position.z, in.world_position.y * 0.8) * 6.3);
        color = mix(color, mossy.rgb * vec3(1.22, 1.25, 1.1) * (0.8 + own * 0.3), moss * smoothstep(0.15, 0.55, torn + in.color.b * 0.5));
    } else if settings.tint.w > -0.5 {
        // Every leaf has two faces. Lit on the one we see, it is deep green with a satin sheen;
        // lit on the other, the light crosses it: it turns yellow-green, and glows most when we look towards the sun
        let sun = climate.sun.xyz;
        let day = climate.sun.w * (1.0 - climate.wind.w);
        var face = normalize(cross(q1, q2));
        face *= select(-1.0, 1.0, dot(face, pbr_input.V) >= 0.0);
        face = normalize(t * tn.x * 1.5 + b * tn.y * 1.5 + face * tn.z);
        // Needles let little light through
        behind = smoothstep(0.12, -0.30, dot(face, sun)) * day * (1.0 - settings.tint.w * 2.6);
        let towards = saturate(dot(-pbr_input.V, sun));
        let glow = mix(0.62, 1.50, towards * towards) * mix(0.75, 1.15, surface.a);
        let crossed = pow(color, vec3(0.92)) * vec3(0.66, 0.76, 0.26) * glow;
        let front = color * mix(vec3(1.0), vec3(0.88, 0.97, 0.66), day);
        color = min(mix(front, crossed * mix(vec3(1.0), vec3(1.22, 1.0, 0.86), climate.season.x), behind), vec3(0.88));
        // The light that crosses is received by the far face
        n = normalize(mix(normalize(n + face * 0.6), normalize(n * 0.5 - face * 0.8 + sun * 0.7), behind));
    }
    // Winter leaves already carry their snow: neither the hour of autumn nor the shade of the crown may soil it
    let fir = settings.tint.w < -1.5;
    // On the painted firs the snow in the shade is snow too: what tells it from the needles is that it is not green
    let white = select(select(0.0, smoothstep(0.35, 0.75, min(texel.r, texel.b)), settings.tint.w < -0.5), smoothstep(0.10, 0.34, min(texel.r, texel.b)), fir);
    if settings.tint.w < 0.5 {
        color *= mix(mix(vec3(1.0), vec3(1.18, 1.03, 0.72), warm * warm * 0.7), vec3(1.0), white);
        // The heart of the crown is deep and cool, the leaves of its edge take the light
        color *= mix(mix(vec3(0.58, 0.68, 0.58), vec3(0.33, 0.45, 0.42), climate.sun.w * (1.0 - white)), vec3(1.10), smoothstep(0.12, 0.86, in.color.g));
        // The boughs form masses: some take the light, others keep the shade between them, each with its own green
        let q = in.world_position.xyz;
        let mass = value2(vec2(q.x + q.y * 0.6, q.z - q.y * 0.8) / 1.15) * 0.65 + value2(vec2(q.x - q.z * 0.7, q.y * 1.3) / 0.52) * 0.35;
        color *= mix(vec3(0.56, 0.66, 0.64), vec3(1.18, 1.12, 0.94), smoothstep(0.26, 0.70, mass) * (1.0 - white) + white);
        // Close to the eye a spray shows more than its picture holds: needles, veins, grains of snow
        let close_ = smoothstep(8.0, 2.5, distance(view.world_position, in.world_position.xyz));
        color *= 1.0 + (value2(in.uv * 760.0) * 0.6 + value2(in.uv * 1710.0) * 0.4 - 0.5) * 0.62 * close_;
        // Under a closed sky the light comes from everywhere and goes through the crown: it is never a black mass
        color *= 1.0 + mix(0.75, 0.95, climate.wind.z) * (1.0 - climate.sun.w) * (1.0 - climate.wind.w) * (1.0 - climate.ground.y) * (1.0 - 0.55 * climate.season.x);
        // Young leaves are fresh green, not lime: what leans to yellow is brought back
        let lime = smoothstep(0.50, 0.76, color.r / max(color.g, 0.01)) * step(color.r, color.g * 1.02) * (1.0 - climate.season.x) * (1.0 - climate.wind.w);
        color *= mix(vec3(1.0), vec3(0.74, 0.90, 0.98), lime * (0.75 + 0.25 * (1.0 - climate.sun.w)));
        // and the light that crosses them is golden, never the green of a lamp
        let neon = smoothstep(0.20, 0.46, color.g) * smoothstep(0.50, 0.18, color.b / max(color.g, 0.01)) * smoothstep(0.80, 0.55, color.r / max(color.g, 0.01)) * (1.0 - climate.season.x) * (1.0 - climate.wind.w);
        color *= mix(vec3(1.0), vec3(0.82, 0.60, 0.95), neon);
        // The yellow of the birches is old gold, never lemon
        let lemon = smoothstep(0.80, 1.02, color.g / max(color.r, 0.01)) * climate.season.x;
        color *= mix(vec3(1.0), vec3(1.10, 0.82, 0.62), lemon * mix(1.0, 0.6, climate.sun.w));
    }
    // The greens of a real wood lean towards olive
    if settings.tint.w < 0.35 && settings.tint.w > -0.5 {
        color = mix(vec3(dot(color, vec3(0.25, 0.65, 0.10))), color, 0.84) * vec3(0.92, 0.87, 0.91);
    }
    // Mushrooms, moss and flowers from the painted plates: as they are
    let painted = abs(settings.tint.w - 0.4) < 0.02;
    if painted {
        color = mix(vec3(dot(texel.rgb, vec3(0.25, 0.65, 0.10))), texel.rgb, 0.84) * settings.tint.rgb * mix(0.42, 0.84, in.color.g) * (0.85 + own * 0.25);
        // Stems and blades are greener than the petals they carry, or from afar the whole plant is a pale ball
        color *= mix(vec3(1.0), vec3(0.50, 0.62, 0.42), smoothstep(-0.02, 0.07, texel.g - texel.r) * smoothstep(0.02, 0.12, texel.g - texel.b));
        // Orange petals are warm, they do not glow in the shade of a wood
        color *= mix(vec3(1.0), vec3(0.62, 0.66, 0.80), smoothstep(0.16, 0.42, texel.r - texel.g) * (1.0 - climate.season.x));
        // White petals keep their shape in the sun
        color *= 1.0 - 0.40 * smoothstep(0.38, 0.70, min(color.r, color.g));
        // Under a closed sky nothing lights them but the clouds
        color *= 1.0 + 0.85 * (1.0 - 0.8 * climate.wind.z) * (1.0 - climate.sun.w) * (1.0 - climate.wind.w) * (1.0 - climate.ground.y);
        behind = 0.0;
        n = normalize(normalize(in.world_normal) + (t * tn.x + b * tn.y) * 0.5);
    }
    // Petals keep their own colour, pinks and blues
    if abs(settings.tint.w) < 0.3 {
        color = mix(color, min(texel.rgb * mix(0.85, 1.35, in.color.g), vec3(0.85)), smoothstep(0.0, 0.07, texel.b - texel.g));
    }
    if settings.tint.w < -0.5 {
        // Dark green needles under white pads: the one makes the other
        color = mix(color * select(vec3(0.44, 0.64, 0.72), vec3(0.86, 0.98, 0.92), fir), select(texel.rgb, pow(texel.rgb, vec3(0.72)), fir) * mix(vec3(0.62, 0.71, 0.86), vec3(1.06, 1.05, 1.04), smoothstep(0.05, 0.62, in.color.g)), white);
    }
    if solid {
        // Grains and small lumps, bright above, blue where it turns under
        let q = in.world_position.xyz;
        let lump = vec2(value2(q.xz * 5.1 + q.y * 3.0), value2(q.zx * 5.7 + 31.0 - q.y * 2.0)) - 0.5;
        let grain = vec2(value2(q.xz * 41.0), value2(q.zx * 43.0 + 7.0)) - 0.5;
        n = normalize(normalize(in.world_normal) + vec3(lump.x, 0.0, lump.y) * 0.75 + vec3(grain.x, 0.0, grain.y) * 0.22 * smoothstep(26.0, 8.0, off));
        color = mix(vec3(0.40, 0.52, 0.72), vec3(0.80, 0.84, 0.90), smoothstep(0.05, 0.88, n.y)) * mix(0.74, 1.0, in.color.g);
        behind = 0.0;
    }
    // By night the eye sees hardly any colour in the leaves
    color = mix(color, vec3(dot(color, vec3(0.3, 0.6, 0.1))) * vec3(0.62, 0.70, 0.82), climate.wind.w * mix(0.62, 0.22, climate.season.x));
    // The firs carry theirs in the picture: their needles stay dark and green under it
    let snow = select(select(1.0, 0.30, settings.tint.w < -0.5), 0.0, fir) * climate.ground.y * smoothstep(0.25, 0.75, n.y + tn.x * 0.15) * mix(0.55, 1.0, in.color.g);
    color = mix(color, vec3(0.78, 0.82, 0.88), snow);
    if climate.ground.y > 0.01 {
        // Limbs carry a crest of snow, trunks are plastered on the side of the wind, twigs are white with rime
        let blown = dot(mix(normalize(in.world_normal), n, 0.30).xz, normalize(vec2(0.77, 0.64))) + (value2(vec2(in.world_position.x + in.world_position.z, in.world_position.y) * 4.3) - 0.5) * 0.7 + (value2(vec2(in.world_position.x - in.world_position.z, in.world_position.y * 0.55) * 1.3 + 4.7) - 0.62) * 1.5;
        let rime = select(select(0.38, 0.06, settings.tint.w < -0.5), max(smoothstep(0.02, 0.45, mix(normalize(in.world_normal), n, 0.22).y) * 0.95, smoothstep(0.55, 1.05, blown) * 0.72 * smoothstep(0.75, 0.35, abs(n.y))), settings.tint.w > 0.5) * climate.ground.y;
        // Lumps wider than the furrows of the bark, which only fray their border
        color = mix(color, vec3(0.76, 0.81, 0.88), select(rime, 0.0, fir || painted || abs(settings.tint.w - 0.25) < 0.02));
    }
    let wet = climate.ground.x;
    pbr_input.world_normal = normalize(in.world_normal);
    pbr_input.N = n;
    pbr_input.material.base_color = vec4(color * (1.0 - wet * 0.28), 1.0);
    pbr_input.material.perceptual_roughness = mix(surface.b * select(1.0, 0.82, settings.tint.w < 0.5), surface.b * 0.62, wet * (1.0 - snow));
    // No mirror on the face that the light crosses: seen edge-on it would turn grey
    pbr_input.material.reflectance = vec3(select(0.22, mix(0.12, 0.0, behind), settings.tint.w < 0.5));
    pbr_input.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE | pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    if settings.tint.w < 0.35 && settings.tint.w > -0.5 {
        // Inside a crown in the sun the light goes from leaf to leaf: green and soft, it opens the darkest places
        // and under the moon the crowns stay blue masses, never black ones
        let inner = (climate.sun.w * (1.0 - climate.wind.w) * 2500.0 + climate.wind.w * 1.1) * mix(0.55, 1.0, in.color.g);
        // A leaf between the eye and the sun is a small lantern, above all at the edge of the crown
        let towards_ = saturate(dot(-pbr_input.V, climate.sun.xyz));
        let lantern = behind * smoothstep(0.34, 0.92, in.color.g) * mix(900.0, 6200.0, towards_ * towards_) * climate.sun.w * (1.0 - climate.wind.w);
        pbr_input.material.emissive = vec4(color * (vec3(1.02, 1.08, 0.62) * inner + vec3(1.18, 1.06, 0.40) * lantern) * view.exposure, 0.0);
    }
    if settings.tint.w < -0.5 {
        // Snow sends the light from grain to grain: its own shade is pale blue, never grey
        pbr_input.material.emissive = vec4(color * white * vec3(0.66, 0.84, 1.10) * mix(700.0, 2300.0, climate.sun.w) * (1.0 - climate.wind.w) * (0.35 + 0.65 * in.color.g) * view.exposure, 0.0);
    }
    if painted {
        // People and flowers by night: the lit windows leave them more than a silhouette
        pbr_input.material.emissive = vec4(color * vec3(1.0, 0.86, 0.74) * 1.25 * climate.wind.w * view.exposure, 0.0);
    }
    pbr_input.diffuse_occlusion = vec3(mix(surface.a, 1.0, 0.25) * mix(0.80, 1.0, in.color.g));
    pbr_input.specular_occlusion = surface.a * mix(0.05, 0.32, in.color.g) * (1.0 - behind * 0.9);
@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
}

// Shadows only need the outline of the leaves
@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) {
@if(VISIBILITY_RANGE_DITHER)
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
    if settings.tint.w < 0.5 {
        if in.color.a > 0.5 { discard; }
        if settings.tint.w > -0.5 {
            // and between them, spots as wide as a hand-rail or a wheel: the dapple of a wood in summer
            let sun = settings.climate.sun.xyz;
            let across = normalize(vec3(sun.z + 0.0001, 0.0, -sun.x));
            let p = vec2(dot(in.world_position.xyz, across), dot(in.world_position.xyz, cross(sun, across)));
            if value2(p * 1.15 + 5.0) * 0.72 + value2(p * 2.7) * 0.28 > 0.59 { discard; }
        }
        if textureSample(color_map, color_sampler, in.uv).a < 0.5 { discard; }
    }
}
