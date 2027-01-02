// Houses, church, walls, lamps, rolling stock: one material for everything that people have built.
// colour.rgb: tint, colour.a: what the face is made of. uv: metres on the face (v = height above the foot of a wall).
// Panes of glass: uv from the centre of the pane, colour.r: which room, colour.g: lit at night, colour.b: stained glass.

import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::mesh_view_bindings::view;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
import package::gfx::shaders::common::{open_sky, surroundings, Climate, hash21, hash22, tangent_normal, soak, glint, glitter, sink, overshadow};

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
@group(3) @binding(106) var contact_map: texture_2d<f32>;
@group(3) @binding(107) var contact_sampler: sampler;
@group(3) @binding(108) var bounce_map: texture_3d<f32>;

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
const CLOTH = 21;
const STRAW = 22;

/// Between two lanterns of a tunnel, and the length of its lining from one foot to the other, in metres (see tunnel.rs)
const BAY = 10.5;
const GIRTH = 24.307;

struct Rubble {
    /// How far the stone stands out at this point, 0 in the joints to 1
    high: f32,
    /// Distance to the edge of the stone, in metres
    edge: f32,
    /// Three numbers that belong to the stone
    own: vec3<f32>,
}

/// How many times the picture of the lining is laid in a metre: large stones on the walls, small ones in the vault
const QUARRY = 0.27;
const SMALL = 0.47;
/// Height of the string course that parts them, along the lining (see tunnel.rs)
const COURSE = 4.25;
fn quarry_scale(y: f32) -> f32 {
    return select(QUARRY, SMALL, min(y, GIRTH - y) > COURSE);
}
/// Each bay shows another piece of the picture: the piers hide the change
fn quarry_shift(x: f32) -> vec2<f32> {
    let bay = floor(x / BAY);
    return fract(vec2(bay * 0.377, bay * 0.619));
}

/// The lining: roughly squared stones, whose relief is in the picture. `at`: metres on the wall. `dx`, `dy`: size of a pixel there
fn rubble(at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> Rubble {
    var out: Rubble;
    let scale = quarry_scale(at.y);
    // Their shape only: seen too sharp, the grain would bristle with needles
    out.high = textureSampleGrad(albedo_maps, albedo_sampler, at * scale + quarry_shift(at.x), 29u, max(abs(dx), vec2(0.006)) * sign(dx + 1e-9) * scale * 1.5, max(abs(dy), vec2(0.006)) * sign(dy + 1e-9) * scale * 1.5).a;
    out.edge = out.high * 0.16;
    out.own = textureSampleLevel(noise_map, noise_sampler, at / 6.7, 0.0).xyz;
    return out;
}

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
    // Shade of the eaves, sills, balconies and shutters, worked out with the wall (see masonry.rs)
    let nook = saturate((in.color.a - f32(kind)) / 0.45) * f32(kind == PLASTER || kind == STONE || kind == DRESSED || kind == WOOD);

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
    if kind == PLASTER {
        // Every house has its own coat: sound, scaling, or washed out by the rain
        let coat = fract(tint.r * 37.1 + tint.g * 91.7 + tint.b * 13.3);
        layer = select(select(8u, 24u, coat > 0.40), 23u, coat > 0.68);
        scale = 0.34;
    }
    if kind == CLOTH { layer = 25u; scale = 0.5; }
    if kind == STRAW { layer = 28u; scale = 0.62; }
    if kind == STONE { layer = 9u; scale = 0.42; }
    if kind == PAVING { layer = 16u; scale = 0.5; }
    if kind == DRESSED { layer = 18u; scale = 0.8; }
    if kind == TILES { layer = 10u; scale = 0.5; }
    if kind == WOOD { layer = 11u; scale = 0.55; }
    if kind == GRAVEL { layer = 5u; scale = 0.4; }
    if kind == ASPHALT { layer = 4u; scale = 0.3; }
    var uv = in.uv * scale;
    // Pressed straw: long thin stalks that lie almost level, a little bent
    if kind == STRAW { uv = vec2(in.uv.x * 0.30 + in.uv.y * 0.05, in.uv.y * 3.1 + sin(in.uv.x * 5.3 + floor(in.uv.y * 9.0) * 1.7) * 0.06); }
    // Thickness of the relief, in metres
    var thick = 0.0;
    if kind == STONE { thick = 0.11; }
    if kind == PAVING { thick = 0.055; }
    if kind == TILES { thick = 0.075; }
    if kind == GRAVEL { thick = 0.05; }
    if kind == DRESSED { thick = 0.03; }
    if kind == WOOD { thick = 0.025; }
    if kind == STRAW { thick = 0.012; }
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
        let broad_ = select(1.0, 4.0, kind == STONE);
        deep = sink(albedo_maps, albedo_sampler, uv, layer, s1 * scale * mip * broad_, s2 * scale * mip * broad_, run, select(8, 14, far < 14.0));
        uv -= run * deep;
        let sun = settings.climate.sun;
        let up = dot(sun.xyz, n);
        if up > 0.05 && sun.w > 0.1 && kind != VAULT {
            let slide = vec2(dot(sun.xyz, t), dot(sun.xyz, b)) / max(up, 0.22) * thick * scale;
            lit = mix(1.0, overshadow(albedo_maps, albedo_sampler, uv, layer, s1 * scale * mip, s2 * scale * mip, slide, deep), sun.w * (1.0 - night) * smoothstep(0.05, 0.2, up) * smoothstep(42.0, 24.0, far));
        }
    }
    // The lining of a tunnel: every stone has its own volume, that the eye goes around and the lantern lights from one side
    var stone: Rubble;
    var swell = vec2(0.0);
    var seen_ = 1.0;
    if kind == VAULT {
        scale = quarry_scale(in.uv.y);
        let near = smoothstep(48.0, 20.0, far);
        let deepness = select(0.15, 0.085, scale > 0.4) * near;
        let gx = s1 * mip;
        let gy = s2 * mip;
        let pixel = max(length(gx), length(gy));
        var spot = in.uv;
        if near > 0.01 {
            let eye = normalize(view.world_position - p);
            let run = vec2(dot(eye, t), dot(eye, b)) / max(dot(eye, n), 0.26) * deepness;
            let steps = select(8, 14, far < 16.0);
            var last = 0.0;
            var above = 1.0 - rubble(in.uv, gx, gy).high;
            for (var i = 1; i <= steps; i++) {
                let level = f32(i) / f32(steps);
                let gap = 1.0 - rubble(in.uv - run * level, gx, gy).high - level;
                if gap <= 0.0 { last = mix(last, level, saturate(above / max(above - gap, 0.0001))); break; }
                above = gap;
                last = level;
            }
            spot = in.uv - run * last;
        }
        stone = rubble(spot, gx, gy);
        let step_ = max(pixel * 1.2, 0.014);
        swell = (vec2(rubble(spot + vec2(step_, 0.0), gx, gy).high, rubble(spot + vec2(0.0, step_), gx, gy).high) - stone.high) / step_ * select(0.15, 0.10, scale > 0.4) * smoothstep(0.16, 0.03, pixel);
        // The nearest lantern, seen from this stone: it hangs on the pier, out of the wall
        let bay = (spot.x + 0.85) / BAY;
        let hung = vec2(round(bay) * BAY - 0.85, select(GIRTH - 3.3, 3.3, spot.y < GIRTH * 0.5));
        let to = (hung - spot) / 1.7;
        let slide = to * min(1.0, 2.8 / max(length(to), 0.001)) * deepness;
        if near > 0.01 {
            var hidden = 0.0;
            for (var i = 1; i <= 6; i++) {
                let up = f32(i) / 6.0;
                let rest = 1.0 - stone.high;
                hidden = max(hidden, (rubble(spot + slide * rest * up, gx, gy).high - (stone.high + rest * up)) * (1.25 - up * 0.5));
            }
            // Half way between two lanterns both of them light it
            let alone = smoothstep(0.5, 0.30, abs(bay - round(bay)));
            seen_ = 1.0 - smoothstep(0.01, 0.16, hidden) * alone * near;
        }
        uv = spot * scale + quarry_shift(spot.x);
        layer = 29u;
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
    if kind == PLASTER || kind == STONE || kind == PAVING || kind == DRESSED || kind == VAULT || kind == TILES || kind == WOOD || kind == GRAVEL || kind == ASPHALT || kind == CLOTH || kind == STRAW {
        color = tint * texel.rgb;
        if kind == STRAW { color = tint * mix(vec3(0.20, 0.13, 0.05), vec3(0.74, 0.58, 0.29), smoothstep(0.04, 0.42, dot(texel.rgb, vec3(0.3, 0.6, 0.1)))); }
        rough = surface.b;
        ao = surface.a;
        tn = tangent_normal(surface);
        porosity = 0.8;
        // The bottom of the joints is dark, and the stones shade each other
        let relief = smoothstep(0.001, 0.02, thick) * select(1.0, 0.0, kind == VAULT);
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
        // Stones of several quarries: brown, grey, a few of ochre. From one place to the next one sort leads
        let even = textureSampleLevel(albedo_maps, albedo_sampler, uv, layer, 7.0).rgb;
        let grain = clamp(dot(texel.rgb, vec3(0.30, 0.59, 0.11)) / max(dot(even, vec3(0.30, 0.59, 0.11)), 0.02), 0.30, 1.90);
        let quarry = textureSample(noise_map, noise_sampler, in.uv / 5.3);
        let tone = dot(texel.rgb, vec3(0.30, 0.59, 0.11));
        let body = mix(vec3(tone), texel.rgb, mix(0.34, 0.80, smoothstep(0.35, 0.65, stone.own.x)));
        color = tint * vec3(1.22, 1.03, 0.80) * body * mix(0.78, 1.20, stone.own.z) * (0.78 + quarry.y * 0.44);
        // Old mortar, deep between them: nearly black where no light goes
        let joint = smoothstep(0.045, 0.004, stone.edge);
        color = mix(color, tint * vec3(0.085, 0.072, 0.058), joint * 0.88);
        ao = mix(0.26, 1.0, smoothstep(0.02, 0.62, stone.high)) * mix(1.0, surface.a, 0.6);
        color *= mix(0.16, 1.0, seen_) * mix(0.62, 1.0, smoothstep(0.0, 0.5, stone.high));
        // Here and there an old coat of lime still holds, and fills the joints: no two bays look the same
        let coat = textureSample(noise_map, noise_sampler, in.uv / vec2(8.3, 6.1) + 0.41);
        let limed = smoothstep(0.555, 0.600, coat.x * 0.66 + coat.y * 0.20 + fine.z * 0.14) * smoothstep(0.9, 1.6, min(in.uv.y, GIRTH - in.uv.y));
        color = mix(color, tint * vec3(0.46, 0.42, 0.36) * (0.72 + 0.5 * fine.y) * mix(0.55, 1.0, smoothstep(0.05, 0.45, stone.high)), limed * 0.86);
        swell *= 1.0 - 0.72 * limed;
        ao = mix(ao, 0.92, limed * 0.8);
        // Moss in the joints, from the foot of the wall up, and where the water runs
        let moss = smoothstep(0.46, 0.66, quarry.z * 0.6 + fine.y * 0.4 + 0.22 * smoothstep(2.0, 0.2, in.uv.y) + 0.16 * joint) * smoothstep(4.6, 0.6, min(in.uv.y, GIRTH - in.uv.y));
        color = mix(color, vec3(0.060, 0.085, 0.022) * (0.5 + grain * 0.8) * mix(0.4, 1.0, seen_), moss * mix(0.38, 0.92, 1.0 - smoothstep(0.1, 0.5, stone.high)));
        // Water seeps through (from the springing down: at the crown it would draw rings): the stone turns dark and glistens
        let seep = smoothstep(0.40, 0.56, textureSample(noise_map, noise_sampler, vec2(in.uv.x / 7.0, in.uv.y / 38.0)).y + (fine.x - 0.5) * 0.30) * smoothstep(0.55, 0.15, -n.y);
        // The whole lining sweats: dull only on the proudest faces
        let film = max(seep, 0.42 * smoothstep(0.75, 0.25, stone.own.y));
        color *= 1.0 - 0.52 * film;
        rough = mix(clamp(surface.b, 0.55, 0.95), 0.20 + 0.20 * (1.0 - grain * 0.5), film);
        reflectance = mix(0.34, 0.72, film) * mix(0.15, 1.0, seen_);
        // Between two lanterns the cold light of the mouths lingers
        glow = color * ao * mix(vec3(0.72, 0.76, 0.90) * 95.0, vec3(1.0, 0.64, 0.36) * 0.34, night);
        // Its own shape first, then the marks of the tools
        tn = normalize(vec3(-swell * 1.15 + tangent_normal(surface).xy * 0.75, 1.0));
        porosity = 0.8;
        // Every wet stone holds a spark of the nearest lanterns
        let eye = normalize(view.world_position - p);
        let m = normalize(t * tn.x + b * tn.y + n * tn.z);
        var sparks = vec3(0.0);
        for (var k = -1; k <= 1; k++) {
            let place = vec2((round((in.uv.x + 0.85) / BAY) + f32(k)) * BAY - 0.85, select(GIRTH - 3.3, 3.3, in.uv.y < GIRTH * 0.5)) - in.uv;
            sparks += glint(p, m, eye, mix(0.46, 0.17, film), vec4(p + t * place.x + b * place.y + n * 0.85, 0.12), vec3(1.0, 0.62, 0.28) * mix(5200.0, 15.0, night));
        }
        glow += sparks / (1.0 + max(sparks.r, max(sparks.g, sparks.b)) / mix(3200.0, 9.0, night)) * film * seen_ * ao;
    }
    if kind == STONE && in.uv.y > 1.2 {
        // The tones of a wall of bare stone change from one end to the other
        let rag = textureSample(noise_map, noise_sampler, in.uv / 11.0 + 0.23);
        color *= mix(vec3(0.74, 0.73, 0.74), vec3(1.16, 1.06, 0.92), smoothstep(0.34, 0.66, rag.x)) * mix(0.84, 1.10, rag.z);
    }
    if kind == TILES {
        color *= 0.8 + fine.y * 0.4;
    }
    if kind == CLOTH {
        // The red stripe takes the colour of the shop, the pale one keeps its weave
        let stripe = smoothstep(0.10, 0.30, texel.r - texel.g);
        let weave = mix(1.0, texel.r / 0.45, 0.6);
        color = mix(texel.rgb * 1.05, tint * weave, stripe) * (0.90 + fine.y * 0.14);
        rough = 0.92;
        reflectance = 0.2;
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
        glow = tint * mix(vec3(1.0, 0.44, 0.11), vec3(1.0, 0.74, 0.36), heart) * (0.42 + 2.6 * heart) * mix(17000.0, 52.0, night);
        // (nearly black by itself: its own lamp burns just behind, and would bleach it)
        color = vec3(0.03);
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
            // What hangs behind it: lace, or a lamp on its table. The picture fills the opening
            let size = vec2(tint.b * 5.0, (in.color.a - 4.6) / 0.8 * 3.0);
            var hung = vec4(0.0);
            if tint.b > 0.02 {
                let pick = fract(tint.r * 7.3);
                let lamps = tint.g > 0.5 && fract(tint.r * 11.9) < 0.62;
                let cell = floor(pick * 3.99);
                let at = clamp(vec2(in.uv.x / size.x + 0.5, 0.5 - in.uv.y / size.y), vec2(0.015), vec2(0.985));
                let fit = vec2(1.0, -1.0) / size / vec2(4.0, 2.0) * mip;
                let pane = textureSampleGrad(albedo_maps, albedo_sampler, (vec2(cell, select(0.0, 1.0, lamps)) + at) / vec2(4.0, 2.0), 27u, s1 * fit, s2 * fit).rgb;
                hung = vec4(pane, smoothstep(0.015, 0.09, dot(pane, vec3(0.3, 0.6, 0.1))));
            }
            color = mix(inside * 0.10, hung.rgb * 0.62, hung.a);
            let warm = mix(vec3(1.0, 0.34, 0.06), vec3(1.0, 0.50, 0.15), fract(tint.r * 5.7));
            // A lamp stands somewhere in the room: its light falls off towards the corners of the pane
            let lamp = in.uv - vec2((fract(tint.r * 3.1) - 0.5) * 0.5, 0.18);
            let pool = mix(1.0, 0.30 + 1.55 * exp(-dot(lamp, lamp) * 2.8), night);
            glow = mix(inside * warm, hung.rgb * mix(vec3(1.5, 0.92, 0.48), vec3(1.35), smoothstep(0.05, 0.30, hung.r - hung.b)), hung.a) * pool * (34.0 * night + 2100.0 * gloom) * max(tint.g, 0.9 * gloom * step(0.45, fract(tint.r * 13.7)));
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

    if kind == PLASTER || kind == STONE || kind == DRESSED {
        // Lime and old stone hold the gold of the sun
        color *= mix(vec3(1.0), vec3(1.08, 0.955, 0.84), 1.0 - settings.climate.ground.y * 0.6);
    }
    // Dust and rain marks gather where the sky is hidden
    color *= mix(vec3(1.0), vec3(0.60, 0.54, 0.48), nook * 0.85);
    color = soak(color, wet * (1.0 - 0.6 * step(n.y, 0.2)), porosity);
    rough = mix(rough, rough * 0.55, wet * step(0.2, n.y) * porosity);

    // Snow on the roofs, the sills and the ledges
    let settle = settings.climate.ground.y * select(1.0, smoothstep(6.5, 0.5, -1000.0 - in.uv.y + (fine.x - 0.5) * 7.0), in.uv.y < -900.0);
    var crystal = vec4(n, 0.0);
    if settle > 0.001 && kind != LAMP && kind != GLASS && kind != TAIL && (kind < PATCH_BLACK || kind == MATT || kind == PAVING || kind == DRESSED || kind == CLOTH || kind == STRAW) {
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
        color = s.rgb * mix(vec3(0.58, 0.69, 0.88), vec3(0.95, 0.96, 0.97), smoothstep(-0.25, 0.90, n.y));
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

    // Floors are dark against the walls; walls are dark at their foot, more where something stands before them
    let level_ = smoothstep(0.45, 0.85, n.y);
    let foot = exp(-max(in.uv.y, 0.0) / 0.55) * f32(kind == PLASTER || kind == STONE || kind == DRESSED || kind == VAULT) * (1.0 - abs(n.y));
    let shelter = open_sky(contact_map, contact_sampler, p.xz + n.xz * 0.45, settings.climate.season.z);
    let shade = mix(1.0, shelter, max(level_ * f32(kind == PAVING || kind == GRAVEL || kind == ASPHALT || kind == STONE), foot)) * (1.0 - 0.30 * foot);
    // Never quite black: the sunlit stones close by always send something back
    color *= mix(mix(0.66, 0.42, night), 1.0, smoothstep(0.25, 1.0, shade));
    ao *= mix(mix(0.38, 0.0, night), 1.0, shade);
    ao *= 1.0 - 0.78 * nook;
    // In fine weather a front that turns its back to the sun is frankly in the shade
    let fine_day = settings.climate.sun.w * (1.0 - night);
    if kind != VAULT && kind != LAMP && kind != FLAME { ao *= mix(1.0, select(0.80, 0.90, n.y > 0.7), fine_day); }
    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = clamp(rough, 0.04, 1.0);
    pbr_input.material.metallic = metal;
    pbr_input.material.reflectance = vec3(reflectance);
    pbr_input.diffuse_occlusion = vec3(ao);
    pbr_input.specular_occlusion = ao;
    pbr_input.N = normalize(mix(t * tn.x + b * tn.y + n * tn.z, crystal.xyz, crystal.w));
    // The sunlit walls and ground across the street light this one; the sky between them is narrow
    if kind != VAULT && kind != LAMP && kind != FLAME && kind != GLASS {
        let around = surroundings(bounce_map, contact_sampler, p, n, settings.climate.season.z);
        let facing = max(0.35, 1.0 + 0.8 * (dot(pbr_input.N, n) - 1.0) * 3.0);
        glow += color * (1.0 - metal) * ao * around.light * facing * 0.3183 * settings.climate.sun.w;
        pbr_input.diffuse_occlusion *= mix(select(0.42, 0.60, n.y > 0.7), 1.0, around.sky);
    }
    pbr_input.material.emissive = vec4(glow * view.exposure, 0.0);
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
