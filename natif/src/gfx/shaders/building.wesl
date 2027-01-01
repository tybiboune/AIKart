// Houses, church, walls, lamps, rolling stock: one material for everything that people have built.
// colour.rgb: tint, colour.a: what the face is made of. uv: metres on the face (v = height above the foot of a wall).
// Panes of glass: uv from the centre of the pane, colour.r: which room, colour.g: lit at night, colour.b: stained glass.

import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import package::gfx::shaders::common::{Climate, hash21, hash22, tangent_normal, soak, glint, glitter, sink, overshadow};

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{VertexOutput, FragmentOutput}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct BuildingSettings {
    climate: Climate,
    options: vec4<f32>,
    /// Two for each lamp: place and radius, then intensity (cd)
    glints: array<vec4<f32>, 128>,
}

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;
@group(3) @binding(100) var albedo_maps: texture_2d_array<f32>;
@group(3) @binding(101) var albedo_sampler: sampler;
@group(3) @binding(102) var surface_maps: texture_2d_array<f32>;
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: BuildingSettings;

const PLASTER = 1;
const STONE = 2;
const TILES = 3;
const WOOD = 4;
const GLASS = 5;
const METAL = 6;
const LAMP = 7;
const LACQUER = 8;
const TAIL = 9;
const GRAVEL = 10;
const ASPHALT = 11;
const PATCH_BLACK = 12;
const PATCH_BROWN = 13;
const MATT = 14;
const SNOW = 15;
const ICE = 16;
const FLAME = 17;
const PAVING = 18;
const DRESSED = 19;
const VAULT = 20;

/// The room behind a pane: a box seen through the window, whatever the angle
fn room(pane: vec2<f32>, ray: vec3<f32>, id: f32, stained: f32) -> vec3<f32> {
    let half = vec2(1.7, 1.25);
    let depth = 2.6 + id * 1.8;
    let start = vec3(pane, 0.0);
    let inv = 1.0 / (sign(ray) * max(abs(ray), vec3(1e-4)));
    let tx = (sign(ray.x) * half.x - start.x) * inv.x;
    let ty = (sign(ray.y) * half.y - start.y) * inv.y;
    let tz = depth * inv.z;
    let t = min(tx, min(ty, tz));
    let hit = start + ray * t;
    let papers = array(vec3(0.62, 0.50, 0.36), vec3(0.50, 0.56, 0.48), vec3(0.66, 0.60, 0.50), vec3(0.52, 0.42, 0.40));
    let paper = papers[i32(id * 3.99)];
    var color = paper;
    if t == ty {
        color = select(vec3(0.74, 0.72, 0.68), vec3(0.26, 0.15, 0.08) * (0.8 + 0.3 * step(0.5, fract(hit.z * 4.0))), ray.y < 0.0);
    } else if t == tz {
        // Back wall: a picture, a cupboard, a door
        let q = vec2(hit.x - (id - 0.5) * 1.4, hit.y);
        let picture = step(abs(q.x), 0.42) * step(abs(q.y - 0.35), 0.3);
        color = mix(color, vec3(0.08, 0.05, 0.03), picture);
        color = mix(color, hash21(vec2(id * 91.0, floor(q.x * 6.0))) * vec3(0.5, 0.42, 0.34), step(abs(q.x), 0.36) * step(abs(q.y - 0.35), 0.24));
        let cupboard = step(abs(hit.x + (id - 0.5) * 2.2), 0.5) * step(hit.y, 0.15);
        color = mix(color, vec3(0.20, 0.11, 0.05), cupboard);
    }
    // Light falls off away from the lamp hanging in the middle
    let lamp = vec3((id - 0.5) * 0.6, 0.55, depth * 0.5);
    let d = distance(hit, lamp);
    color *= 0.28 + 1.1 / (0.6 + d * d);
    // The lampshade itself
    let along = dot(lamp - start, ray);
    let off = distance(start + ray * along, lamp);
    color = mix(color, vec3(5.0, 3.9, 2.4), smoothstep(0.19, 0.15, off) * step(along, t));
    // Curtains drawn to the sides
    let open = 0.26 + 0.14 * fract(id * 7.3);
    let fold = 0.75 + 0.25 * sin(pane.x * 46.0 + sin(pane.y * 3.0));
    let curtain = smoothstep(open, open + 0.02, abs(pane.x) + pane.y * 0.05);
    color = mix(color, vec3(0.78, 0.72, 0.60) * fold * 0.75, curtain * step(0.35, fract(id * 13.7)));
    return color;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let n = normalize(in.world_normal);
    let kind = i32(in.color.a + 0.5);
    let night = settings.climate.wind.w;
    // Under a dark sky people light their lamps before the evening
    let gloom = (1.0 - night) * (1.0 - settings.climate.sun.w) * smoothstep(0.05, 0.35, max(settings.climate.ground.w, max(settings.climate.wind.z, settings.climate.ground.y)));
    let wet = settings.climate.ground.x;
    let tint = in.color.rgb;

    // Frame of the face, from the way the uv run over it
    let q1 = dpdx(p);
    let q2 = dpdy(p);
    let s1 = dpdx(in.uv);
    let s2 = dpdy(in.uv);
    let turn = select(-1.0, 1.0, s1.x * s2.y - s2.x * s1.y > 0.0);
    let t = normalize((q1 * s2.y - q2 * s1.y) * turn + vec3(1e-7));
    let b = normalize((q2 * s1.x - q1 * s2.x) * turn + vec3(1e-7));
    let mip = exp2(view.mip_bias);

    let fine = textureSample(noise_map, noise_sampler, (p.xz + p.y * 0.7) / 5.0);
    let broad = textureSample(noise_map, noise_sampler, (p.xz + p.y * 0.4) / 31.0);

    var layer = 8u;
    var scale = 0.4;
    if kind == STONE { layer = 9u; scale = 0.42; }
    if kind == PAVING { layer = 16u; scale = 0.5; }
    if kind == DRESSED { layer = 18u; scale = 0.8; }
    if kind == TILES { layer = 10u; scale = 0.5; }
    if kind == WOOD { layer = 11u; scale = 0.55; }
    if kind == GRAVEL { layer = 5u; scale = 0.4; }
    if kind == ASPHALT { layer = 4u; scale = 0.3; }
    if kind == VAULT { layer = 9u; scale = 0.47; }
    // Above the string course the vault is made of cut stones, in long even rows; the walls are rubble
    let hewn = kind == VAULT && n.y < -0.183;
    if hewn { layer = 17u; scale = 0.42; }
    var uv = in.uv * scale;
    // Thickness of the relief, in metres
    var thick = 0.0;
    if kind == VAULT { thick = select(0.085, 0.035, hewn); }
    if kind == STONE { thick = 0.11; }
    if kind == PAVING { thick = 0.055; }
    if kind == TILES { thick = 0.075; }
    if kind == GRAVEL { thick = 0.05; }
    if kind == DRESSED { thick = 0.03; }
    if kind == WOOD { thick = 0.025; }
    let far = length(view.world_position - p);
    thick *= smoothstep(42.0, 24.0, far);
    var lit = 1.0;
    var deep = 0.0;
    if thick > 0.001 {
        // The stones stand out of their joints: the eye looks past the near ones
        let eye = normalize(view.world_position - p);
        let slant = vec3(dot(eye, t), dot(eye, b), max(dot(eye, n), 0.18));
        let run = slant.xy / slant.z * thick * scale;
        // Only the shape of the stones: their grain would turn into pits, and the wall into a sponge
        let broad_ = select(1.0, 4.0, kind == VAULT || kind == STONE);
        deep = sink(albedo_maps, albedo_sampler, uv, layer, s1 * scale * mip * broad_, s2 * scale * mip * broad_, run, select(8, 14, far < 14.0));
        uv -= run * deep;
        let sun = settings.climate.sun;
        let up = dot(sun.xyz, n);
        if up > 0.05 && sun.w > 0.1 && kind != VAULT {
            let slide = vec2(dot(sun.xyz, t), dot(sun.xyz, b)) / max(up, 0.22) * thick * scale;
            lit = mix(1.0, overshadow(albedo_maps, albedo_sampler, uv, layer, s1 * scale * mip, s2 * scale * mip, slide, deep), sun.w * (1.0 - night) * smoothstep(0.05, 0.2, up) * smoothstep(42.0, 24.0, far));
        }
    }
    let texel = textureSampleGrad(albedo_maps, albedo_sampler, uv, layer, s1 * scale * mip, s2 * scale * mip);
    let surface = textureSampleGrad(surface_maps, albedo_sampler, uv, layer, s1 * scale * mip, s2 * scale * mip);

    var color = tint;
    var rough = 0.55;
    var ao = 1.0;
    var metal = 0.0;
    var reflectance = 0.42;
    var tn = vec3(0.0, 0.0, 1.0);
    var glow = vec3(0.0);
    var porosity = 0.3;
    if kind == PLASTER || kind == STONE || kind == PAVING || kind == DRESSED || kind == VAULT || kind == TILES || kind == WOOD || kind == GRAVEL || kind == ASPHALT {
        color = tint * texel.rgb;
        rough = surface.b;
        ao = surface.a;
        tn = tangent_normal(surface);
        porosity = 0.8;
        // The bottom of the joints is dark, and the stones shade each other
        let relief = smoothstep(0.001, 0.02, thick) * select(1.0, 0.55, kind == VAULT);
        color *= mix(1.0, mix(1.10, 0.50, smoothstep(0.25, 0.85, deep)) * mix(0.42, 1.0, lit), relief);
        tn = normalize(vec3(tn.xy * mix(1.0, 1.35, relief), tn.z));
        // Weather: every wall is a little different from one place to the next
        color *= 0.86 + broad.x * 0.28;
    }
    if kind == PLASTER || kind == STONE || kind == DRESSED {
        // Damp foot, and long streaks of rain
        let damp = smoothstep(1.1, 0.0, in.uv.y + (fine.x - 0.5) * 0.9);
        color = mix(color, color * vec3(0.52, 0.50, 0.42), damp * 0.7);
        let streak = smoothstep(0.52, 0.8, textureSample(noise_map, noise_sampler, vec2(in.uv.x / 2.3, in.uv.y / 40.0)).z);
        color *= 1.0 - streak * 0.10;
        if kind == PLASTER {
            // Limewash laid by hand: clouds of tone, coats worn to the paler one below, dirt under the eaves
            let cloud = textureSample(noise_map, noise_sampler, in.uv / 6.1 + vec2(tint.g * 7.0, tint.r * 3.0));
            let patch_ = textureSample(noise_map, noise_sampler, in.uv / 2.7 + vec2(tint.r * 5.0, 0.4));
            let grey = dot(color, vec3(0.3, 0.6, 0.1));
            color *= mix(0.90, 1.08, smoothstep(0.28, 0.72, cloud.x));
            color = mix(color, mix(vec3(grey), color, 0.55) * vec3(1.24, 1.18, 1.08), smoothstep(0.50, 0.78, patch_.y) * 0.42);
            color *= mix(vec3(1.0), vec3(0.74, 0.70, 0.62), smoothstep(0.55, 0.80, cloud.z * 0.6 + patch_.x * 0.4) * 0.6);
        }
    }
    if kind == VAULT {
        // Dark joints, stones of several quarries, and water that seeps down the wall
        let round_ = textureSampleGrad(albedo_maps, albedo_sampler, uv, layer, s1 * scale * mip * 4.0, s2 * scale * mip * 4.0).a;
        // Lime mortar in the joints: darker than the stones, never black
        let joint = 1.0 - smoothstep(0.18, 0.55, round_);
        color = mix(color * 1.08, mix(color * 0.55, vec3(0.26, 0.23, 0.19), 0.60) * 0.90, joint * select(1.0, 0.6, hewn)) * mix(vec3(0.62, 0.56, 0.54), vec3(0.60, 0.57, 0.57), f32(hewn));
        let quarry = textureSample(noise_map, noise_sampler, in.uv / 5.3);
        let sorts = mix(vec3(1.10, 0.96, 0.80), vec3(0.66, 0.68, 0.76), smoothstep(0.38, 0.60, quarry.x)) * (0.58 + quarry.y * 0.76);
        if hewn {
            // Courses along the tunnel, joints broken from one to the next
            let wave = (textureSample(noise_map, noise_sampler, in.uv / 0.9).xy - 0.5) * 0.045;
            let size = vec2(0.78, 0.40);
            let row = floor((in.uv.y + wave.y) / size.y);
            let spot = vec2((in.uv.x + wave.x) / size.x + fract(row * 0.618) * 0.9 + 0.5 * (row - 2.0 * floor(row * 0.5)), (in.uv.y + wave.y) / size.y);
            let cell = fract(spot);
            let gap = min(cell, 1.0 - cell) * size;
            let soft = fwidth(in.uv.x) + fwidth(in.uv.y);
            let seam = (1.0 - smoothstep(0.008, 0.026 + soft, min(gap.x, gap.y))) * smoothstep(0.20, 0.03, soft);
            let dice = fract(sin(dot(vec2(floor(spot.x), row), vec2(12.99, 78.23))) * vec2(43758.5, 24634.6));
            color *= mix(vec3(0.74, 0.74, 0.78), vec3(1.20, 1.10, 0.94), dice.x) * mix(0.82, 1.16, dice.y) * mix(vec3(1.0), sorts, 0.25);
            color *= 1.0 - 0.62 * seam;
            // Each stone is rounded towards its joints
            let fall = smoothstep(vec2(0.10), vec2(0.0), gap) * sign(0.5 - cell);
            tn = normalize(tn + vec3(-fall.x, fall.y, 0.0) * 0.55 * smoothstep(0.12, 0.02, soft));
        } else {
            color *= sorts;
        }
        // Moss at the foot and where the water runs
        let moss = smoothstep(0.50, 0.68, quarry.z * 0.6 + fine.y * 0.4 + 0.24 * smoothstep(2.0, 0.2, in.uv.y)) * smoothstep(4.2, 0.6, in.uv.y);
        color = mix(color, color * vec3(0.62, 0.92, 0.36), moss * 0.75);
        // (from the springing down: at the crown it would draw rings)
        let seep = smoothstep(0.56, 0.74, textureSample(noise_map, noise_sampler, vec2(in.uv.x / 7.0, in.uv.y / 38.0)).y + (fine.x - 0.5) * 0.30) * smoothstep(0.55, 0.15, -n.y);
        color *= 1.0 - 0.30 * seep;
        // A film of water fills the grain of the stone: a soft sheen, not a dust of sparks
        rough = mix(rough, 0.62, seep * 0.7);
        // The stone is grey-beige, the gold comes from the lanterns; between two of them the cold light of the mouths lingers
        color = mix(vec3(dot(color, vec3(0.30, 0.59, 0.11))), color, 0.68);
        glow = color * ao * vec3(0.52, 0.74, 1.12) * mix(1000.0, 1.4, night);
        reflectance = mix(reflectance, 0.22, seep);
        tn = normalize(vec3(tn.xy * 0.95 * (1.0 - 0.75 * seep), tn.z));
    }
    if kind == STONE && in.uv.y > 1.2 {
        // The tones of a wall of bare stone change from one end to the other
        let rag = textureSample(noise_map, noise_sampler, in.uv / 11.0 + 0.23);
        color *= mix(vec3(0.74, 0.73, 0.74), vec3(1.16, 1.06, 0.92), smoothstep(0.34, 0.66, rag.x)) * mix(0.84, 1.10, rag.z);
    }
    if kind == TILES {
        color *= 0.8 + fine.y * 0.4;
    }
    if kind == METAL { metal = 1.0; rough = 0.42 + fine.z * 0.2; }
    if kind == LACQUER {
        rough = 0.2;
        reflectance = 0.6;
        // Road dirt thrown on the lower part
        let dirt = smoothstep(0.9, 0.2, in.uv.y + fine.x * 0.4) * 0.45;
        color = mix(color, vec3(0.16, 0.13, 0.10), dirt);
        rough = mix(rough, 0.8, dirt);
    }
    if kind == MATT { rough = 0.94; reflectance = 0.25; color *= 0.88 + fine.y * 0.2; }
    if kind == PATCH_BLACK || kind == PATCH_BROWN {
        let patch_ = smoothstep(0.5, 0.525, textureSample(noise_map, noise_sampler, in.uv * 0.21).x);
        let dark = select(vec3(0.016, 0.014, 0.013), vec3(0.21, 0.075, 0.025), kind == PATCH_BROWN);
        color = mix(color, dark, patch_);
        rough = 0.85;
        reflectance = 0.3;
    }
    if kind == LAMP {
        glow = tint * vec3(1.0, 0.60, 0.24) * (95.0 * night + 6500.0 * gloom);
        // Unlit, a pane is dark glass that holds a little of the sky
        color = mix(vec3(0.085, 0.100, 0.105), vec3(0.7), saturate(night + gloom));
        rough = mix(0.10, 0.3, saturate(night + gloom));
        reflectance = 0.7;
    }
    if kind == FLAME {
        // Frosted panes: bright around the flame, amber towards the iron
        let heart = exp(-dot(in.uv, in.uv) * 90.0);
        glow = tint * mix(vec3(1.0, 0.44, 0.11), vec3(1.0, 0.74, 0.36), heart) * (0.16 + 1.25 * heart) * mix(4300.0, 34.0, night);
        color = vec3(0.7);
        rough = 0.3;
    }
    if kind == TAIL {
        glow = tint * mix(900.0, 9.0, night);
        color = tint * 0.4;
        rough = 0.25;
    }
    if kind == GLASS {
        let to_eye = normalize(view.world_position - p);
        // A pane is never quite flat: the reflections of two windows differ
        let bow = (hash22(vec2(tint.r * 57.0, 3.0)) - 0.5) * 0.03 + in.uv * 0.012;
        tn = normalize(vec3(bow, 1.0));
        rough = 0.05;
        reflectance = 0.62;
        porosity = 0.0;
        if tint.b > 0.5 {
            let cell = floor(in.uv * vec2(7.0, 5.0));
            let h = hash21(cell + tint.r * 31.0);
            let lead = smoothstep(0.06, 0.1, min(fract(in.uv.x * 7.0), fract(in.uv.y * 5.0)));
            let hues = array(vec3(0.55, 0.04, 0.03), vec3(0.04, 0.10, 0.50), vec3(0.62, 0.38, 0.04), vec3(0.05, 0.32, 0.12));
            color = hues[i32(h * 3.99)] * 0.35 * lead;
            glow = hues[i32(h * 3.99)] * lead * (4.0 * night + 240.0 * gloom) * tint.g;
        } else {
            let ray = vec3(dot(-to_eye, t), dot(-to_eye, b), dot(-to_eye, -n));
            let inside = room(in.uv, normalize(ray), tint.r, 0.0);
            color = inside * 0.10;
            let warm = mix(vec3(1.0, 0.34, 0.06), vec3(1.0, 0.50, 0.15), fract(tint.r * 5.7));
            glow = inside * warm * (10.0 * night + 2100.0 * gloom) * max(tint.g, 0.9 * gloom * step(0.45, fract(tint.r * 13.7)));
            // The sky, its clouds and the sunlit houses across the street, on the panes
            let mirror = reflect(-to_eye, normalize(n + (t * bow.x + b * bow.y) * 1.6));
            let at = textureSampleLevel(noise_map, noise_sampler, mirror.xz / (max(mirror.y, 0.0) + 0.35) * 0.24 + p.xz / 300.0, 1.0);
            let above = mix(mix(vec3(6200.0, 7400.0, 8800.0), vec3(1900.0, 3500.0, 6600.0), max(mirror.y, 0.0)), vec3(14500.0, 14000.0, 13200.0), smoothstep(0.47, 0.62, at.x));
            let front = vec3(3900.0, 3000.0, 1950.0) * (0.35 + at.z);
            let light = mix(front, above, smoothstep(0.02, 0.22, mirror.y + (at.y - 0.5) * 0.3));
            let slant = 1.0 - saturate(dot(n, to_eye));
            glow += light * mix(0.28, 1.0, settings.climate.sun.w) * (0.10 + 0.70 * slant * slant * slant * slant) * (1.0 - night) * pow(max(settings.climate.sun.y, 0.02), 0.6);
        }
    }

    color = soak(color, wet * (1.0 - 0.6 * step(n.y, 0.2)), porosity);
    rough = mix(rough, rough * 0.55, wet * step(0.2, n.y) * porosity);

    // Snow on the roofs, the sills and the ledges
    let settle = settings.climate.ground.y;
    var crystal = vec4(n, 0.0);
    if settle > 0.001 && kind != LAMP && kind != GLASS && kind != TAIL && (kind < PATCH_BLACK || kind == MATT || kind == PAVING || kind == DRESSED) {
        var snow = smoothstep(0.0, 0.3, settle * 1.3 - (1.0 - smoothstep(0.30, 0.70, n.y)) * 1.35 - fine.x * 0.25);
        // The green of the garden is dull in the cold
        if kind == MATT {
            // On a hedge or a creeper the snow lies in heaps, not leaf by leaf
            let heap = textureSample(noise_map, noise_sampler, vec2((p.x + p.z) * 0.8, p.y * 1.25 + (p.x - p.z) * 0.3) / 5.5);
            snow = settle * smoothstep(0.44, 0.74, n.y * 0.72 + (heap.x - 0.5) * 1.5 + (heap.z - 0.5) * 0.5 + 0.10);
        }
        if kind == MATT { color *= mix(vec3(1.0), vec3(0.62, 0.55, 0.66), settle * smoothstep(0.0, 0.06, tint.g - tint.r)); }
        let s = textureSampleGrad(albedo_maps, albedo_sampler, p.xz * 0.36, 7u, q1.xz * 0.36, q2.xz * 0.36);
        color = mix(color, s.rgb, snow);
        rough = mix(rough, 0.7, snow);
        metal *= 1.0 - snow;
        tn = normalize(mix(tn, vec3(0.0, 0.0, 1.0), snow * 0.85));
        ao = mix(ao, 1.0, snow);
        crystal = glitter(p, n, length(view.world_position - p));
        crystal.w *= snow;
    }
    if kind == SNOW {
        let q = p.xz + p.y * vec2(0.8, 0.6);
        let gx = (q1.xz + q1.y * vec2(0.8, 0.6)) * 0.36 * mip;
        let gy = (q2.xz + q2.y * vec2(0.8, 0.6)) * 0.36 * mip;
        let s = textureSampleGrad(albedo_maps, albedo_sampler, q * 0.36, 7u, gx, gy);
        let r = textureSampleGrad(surface_maps, albedo_sampler, q * 0.36, 7u, gx, gy);
        // The light that wanders inside comes out blue at the bottom of the hollows
        color = s.rgb * mix(vec3(0.90, 0.945, 1.0), vec3(1.0), smoothstep(-0.2, 0.6, n.y));
        rough = r.b;
        ao = r.a;
        reflectance = 0.35;
        let soft = tangent_normal(r);
        tn = vec3(soft.xy * 0.7, soft.z);
        crystal = glitter(p, n, length(view.world_position - p));
    }
    if kind == ICE {
        color = vec3(0.50, 0.62, 0.72);
        rough = 0.07;
        reflectance = 0.75;
        tn = normalize(vec3((fine.x - 0.5) * 0.4, sin(in.uv.x * 40.0) * 0.12, 1.0));
    }
    rough = mix(rough, 0.16, crystal.w);

    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = clamp(rough, 0.04, 1.0);
    pbr_input.material.metallic = metal;
    pbr_input.material.reflectance = vec3(reflectance);
    pbr_input.diffuse_occlusion = vec3(ao);
    pbr_input.specular_occlusion = ao;
    pbr_input.material.emissive = vec4(glow * view.exposure, 0.0);
    pbr_input.N = normalize(mix(t * tn.x + b * tn.y + n * tn.z, crystal.xyz, crystal.w));
    // Wet pavement
    if wet > 0.02 && n.y > 0.8 && (kind == STONE || kind == PAVING) && settings.glints[1].w > 0.0 {
        let eye = normalize(view.world_position - p);
        let ground = normalize(mix(n, pbr_input.N, 0.4));
        let r = mix(0.4, 0.2, smoothstep(0.35, 0.7, fine.x * 0.6 + ao * 0.4));
        var sum = vec3(0.0);
        for (var i = 0; i < 64; i++) {
            let light = settings.glints[i * 2 + 1];
            if light.w <= 0.0 { break; }
            sum += glint(p, ground, eye, r, settings.glints[i * 2], light.rgb);
        }
        sum = sum / (1.0 + max(sum.r, max(sum.g, sum.b)) / 45.0);
        pbr_input.material.emissive += vec4(sum * wet * ao * view.exposure, 0.0);
    }

@if(PREPASS_PIPELINE) {
    // The bottom of the relief passes more slowly than its surface: the next frame must look for it where it really is
    var moved = in;
    let below = normalize(view.world_position - p) * (deep * thick / max(dot(normalize(view.world_position - p), n), 0.18));
    moved.world_position = vec4(in.world_position.xyz - below, 1.0);
    @if(MOTION_VECTOR_PREPASS)
    moved.previous_world_position = vec4(in.previous_world_position.xyz - below, 1.0);
    return deferred_output(moved, pbr_input);
}
@else {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
