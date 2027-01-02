// Lacquer, chrome and gold. What makes them is what they mirror: a sky with its clouds, a line of trees and slopes that
// streams past, the road below and the sun. The probes of the engine are too coarse to draw it on shapes this small, so
// that world is drawn here, for one direction and one place.
// colour.rgb: tint, colour.a: how clean the lacquer is.

import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::mesh_view_bindings::view;
import package::gfx::shaders::common::Climate;

@if(PREPASS_PIPELINE)
import bevy_pbr::{prepass::io::{VertexOutput, FragmentOutput}, deferred::functions::deferred_output};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct CarSettings {
    climate: Climate,
    /// x: 0 lacquer, 1 chrome, 2 gold, 3 glass, 4 rubber and matt parts; y: 1 under a vault; z: light the gold gives by itself (cd/m2)
    options: vec4<f32>,
}
@group(3) @binding(103) var noise_map: texture_2d<f32>;
@group(3) @binding(104) var noise_sampler: sampler;
@group(3) @binding(105) var<uniform> settings: CarSettings;

/// The light that comes from a direction (cd/m2). `blur`: 0 for a mirror, 1 for brushed metal
fn world(r: vec3<f32>, p: vec3<f32>, blur: f32) -> vec3<f32> {
    let climate = settings.climate;
    let night = climate.wind.w;
    let clear = climate.sun.w;
    let bright = pow(max(climate.sun.y, 0.02), 0.6);
    let flat_ = normalize(r.xz + vec2(0.0001, 0.0));
    // The scenery stands on a wide ring around the vehicle: its outline slides along the bodywork with the speed
    let hit = p.xz + flat_ * 16.0;
    let far = textureSampleLevel(noise_map, noise_sampler, hit / 43.0, blur * 3.0);
    let close = textureSampleLevel(noise_map, noise_sampler, vec2(hit.x + hit.y, r.y * 14.0 + hit.x - hit.y) / 12.0, 2.0 + blur * 4.0);

    if settings.options.y > 0.5 {
        // Stones in the light of the lanterns, that pass one after the other on both sides
        let dim = 1.0 - night * 0.9975;
        let height = smoothstep(-0.1, 0.35, r.y) * smoothstep(1.0, 0.45, r.y);
        var light = vec3(1.0, 0.70, 0.42) * (70.0 + 620.0 * height * (0.4 + close.x));
        let lamp = smoothstep(0.17 + blur * 0.2, 0.0, abs(r.y - 0.42)) * smoothstep(0.50, 0.58, far.x);
        light += vec3(1.0, 0.72, 0.42) * 6800.0 * lamp;
        // The wet road below sends the lanterns back, broken up
        let floor_ = vec3(1.0, 0.68, 0.38) * (26.0 + 420.0 * smoothstep(0.50, 0.66, close.x) * smoothstep(-0.75, -0.15, r.y));
        return mix(floor_, light, smoothstep(-0.10 - blur * 0.4, 0.06 + blur * 0.3, r.y)) * dim;
    }

    let up = max(r.y, 0.0);
    let clouds = textureSampleLevel(noise_map, noise_sampler, r.xz / (up + 0.32) * 0.20 + p.xz / 380.0, blur * 4.0);
    let heap = smoothstep(0.47, 0.60, clouds.x);
    let blue = mix(vec3(7000.0, 8200.0, 9400.0), vec3(1350.0, 2900.0, 6400.0), sqrt(up));
    let cover = vec3(2300.0, 2500.0, 2750.0) * (0.45 + 1.1 * clouds.x) * (1.0 - 0.55 * climate.wind.z);
    let day = mix(cover, mix(blue, vec3(15500.0, 15000.0, 14200.0), heap * 0.85), clear) * bright;
    let dark = vec3(0.24, 0.42, 1.05) * (0.5 + clouds.x);
    var light = mix(day, dark, night);

    // Trees, roofs and slopes against the sky
    let line_ = 0.05 + 0.85 * smoothstep(0.40, 0.72, far.x) + (close.y - 0.5) * 0.05;
    let open = smoothstep(line_ - 0.03 - blur * 0.3, line_ + 0.03 + blur * 0.3, r.y);
    let leaves = mix(vec3(500.0, 680.0, 260.0), vec3(900.0, 560.0, 190.0), climate.season.x);
    let snowy = mix(leaves, vec3(2200.0, 2500.0, 2900.0), climate.ground.y * 0.7);
    var slope = mix(snowy * (0.35 + 1.6 * close.x) * mix(0.30, 1.35, clear) * bright, vec3(0.05, 0.05, 0.06), night);
    // At night the windows and the lamps of the street
    slope += vec3(1.0, 0.62, 0.28) * 22.0 * night * smoothstep(0.64, 0.76, close.x) * smoothstep(0.02, 0.2, r.y) * smoothstep(0.7, 0.35, r.y);
    light = mix(slope, light, open);

    // The road, dark right under the vehicle where its own shadow lies
    let grey = mix(vec3(3300.0, 3100.0, 2850.0), vec3(8800.0, 9200.0, 9900.0), climate.ground.y);
    let road = mix(grey * mix(0.16, 1.0, clear) * bright, vec3(0.05, 0.06, 0.09), night) * mix(1.0, 0.12, smoothstep(-0.25, -0.85, r.y));
    light = mix(light, road, smoothstep(0.03 + blur * 0.3, -0.05 - blur * 0.3, r.y));

    // The sun itself, wide enough to be seen
    let sun = max(dot(r, climate.sun.xyz), 0.0);
    light += vec3(1.0, 0.90, 0.74) * clear * (1.0 - night) * mix(230000.0 * pow(sun, 1400.0) + 9000.0 * pow(sun, 60.0), 14000.0 * pow(sun, 18.0), blur);
    return light;
}

/// The light of a studio, laid over the reflections of the place: a bright sky above, a dark line at the horizon,
/// two upright strips on the sides. Whatever the scenery, a tube shows light and dark bands, as polished metal does.
/// x: from the sky, y: from the strips
fn studio(n: vec3<f32>, eye: vec3<f32>, slide: f32) -> vec2<f32> {
    let side = normalize(cross(vec3(0.0, 1.0, 0.0), eye));
    let q = vec2(dot(n, side), dot(n, cross(eye, side)));
    // A light grey body, the glow of the sky towards the top, a dark line low down, and the road that lights it from below
    let above = mix(0.10 + 0.30 * smoothstep(-0.02, -0.55, q.y), 0.26 + 0.62 * smoothstep(0.16, 0.86, q.y), smoothstep(0.02, 0.14, q.y)) * (1.0 - 0.72 * exp(-pow((q.y + 0.72) / 0.11, 2.0))) + 0.26 * smoothstep(-0.80, -0.96, q.y);
    let gap = (1.0 - 0.74 * exp(-pow((q.x - 0.44 - slide * 0.2) / 0.13, 2.0))) * (1.0 - 0.70 * exp(-pow((q.x + 0.78) / 0.12, 2.0)));
    let level = smoothstep(-0.85, -0.2, q.y);
    let strips = exp(-pow((q.x + 0.42 - slide * 0.3) / 0.11, 2.0)) + 0.55 * exp(-pow((q.x - 0.72 - slide * 0.2) / 0.065, 2.0)) + 0.75 * exp(-pow((q.y - 0.64) / 0.075, 2.0));
    return vec2(above * gap, strips * level);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // A vehicle that brushes past the eye melts away rather than hide the race
    let away = distance(view.world_position, in.world_position.xyz);
    if away < 1.5 {
        let draw = fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715))));
        if smoothstep(1.0, 1.5, away) < draw { discard; }
    }
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let climate = settings.climate;
    let tint = in.color.rgb;
    let eye = normalize(view.world_position - p);
    var n = normalize(in.world_normal);
    // Polygons seen past their edge would mirror what lies behind them
    n = normalize(n + eye * max(0.04 - dot(n, eye), 0.0));
    let slant = 1.0 - saturate(dot(n, eye));
    let fresnel = slant * slant * slant * slant * slant;
    let r = reflect(-eye, n);

    var glow = vec3(0.0);
    var veil = 1.0;
    // What the scenery sends back into the shade, and a thin edge of light: the kart never drowns in a dark place
    let night = climate.wind.w;
    let vault = saturate(settings.options.y);
    let gloom = (1.0 - climate.sun.w) * (1.0 - night);
    // Towards the mouth of a tunnel the eye opens to the day outside: the lanterns on the kart must not grow with it
    let steady = mix(1.0, min(exp2(-(13.2 - 9.5 * night)) / 1.2 / view.exposure, 1.0), vault);
    // Stronger from above: a light without direction would flatten the shapes
    let lift = (mix(110.0 * gloom, 300.0, vault) * (1.0 - night) + mix(0.56, 0.30, vault) * night) * mix(mix(0.30, 0.10, night), mix(1.35, 1.75, night), saturate(n.y * 0.5 + 0.5));
    // Tyres and frame in the shade of the trees: what the sky and the road send under there. In the sun it does not show
    let under = vec3(0.90, 0.99, 1.10) * 720.0 * climate.sun.w * (1.0 - night) * (1.0 - vault) * mix(0.55, 1.25, saturate(n.y * 0.5 + 0.5));
    let rim = slant * slant * slant * (vec3(0.55, 0.70, 1.0) * 3.0 * night + vec3(1.0, 0.82, 0.58) * 1500.0 * vault * (1.0 - night * 0.9975));
    // Colours of the studio: those of the sky, of the lanterns in a tunnel, of the street lamps by night
    var ceiling = world(vec3(0.0, 1.0, 0.0), p, 1.0) * mix(1.25, 2.0, climate.sun.w);
    // Steel is neutral: of the blue of the sky it keeps a hint, and more contrast than colour
    ceiling = mix(vec3(dot(ceiling, vec3(0.30, 0.59, 0.11))) * vec3(1.03, 1.0, 0.96), ceiling, mix(0.22, 0.50, night));
    var strip = ceiling * mix(vec3(1.9), vec3(2.25, 1.90, 1.42), climate.sun.w) + vec3(1.0, 0.62, 0.28) * 5.5 * night;
    if vault > 0.5 {
        ceiling = vec3(1.0, 0.82, 0.64) * 3600.0 * (1.0 - night * 0.9975);
        strip = vec3(1.0, 0.84, 0.66) * 9500.0 * (1.0 - night * 0.9975);
    }
    let passing = textureSampleLevel(noise_map, noise_sampler, p.xz / 31.0, 2.0).x - 0.5;
    // In a tunnel the lanterns of both walls light the flanks, one after the other as they pass
    let aside = normalize(cross(vec3(0.0, 1.0, 0.0), eye));
    let left_ = saturate(dot(n, normalize(aside * 0.78 + vec3(0.0, 0.58, 0.0) + eye * 0.30)));
    let right_ = saturate(dot(n, normalize(aside * -0.78 + vec3(0.0, 0.58, 0.0) + eye * 0.30)));
    let amber = vec3(1.0, 0.80, 0.60) * vault * 1.4 * (1.0 - night * 0.9970);
    let wash = amber * 3100.0 * (left_ * left_ * max(0.60 + passing * 3.6, 0.10) + right_ * right_ * max(0.60 - passing * 3.6, 0.10));
    let spark = amber * 9000.0 * (pow(left_, 26.0) * (0.7 + passing * 2.0) + pow(right_, 26.0) * (0.7 - passing * 2.0));
    // Sheets of metal are never quite flat, and their grain draws the light out
    var place_ = vec2(0.0, -9.0);
@if(VERTEX_UVS_A)
    place_ = in.uv;
    var sheet = n;
    var grain_ = 1.0;
    if place_.y > -5.0 {
        let dent = textureSampleLevel(noise_map, noise_sampler, place_ * 0.55 + n.xz * 0.13, 1.0);
        sheet = normalize(n + (dent.xyz - 0.5) * vec3(0.34, 0.60, 0.34) * select(0.55, 0.22, settings.options.x < 0.5));
        // and a flat one is always a little bulged: a band of light crosses it from edge to edge
        let bulge = select(0.0, select(0.34, 0.62, settings.options.x > 0.5), settings.options.x < 1.5);
        sheet = normalize(sheet + vec3(0.0, bulge * sin(place_.y * 11.0 + n.x * 2.0), 0.0) * smoothstep(0.75, 0.35, abs(n.y)));
        let brushed = textureSampleLevel(noise_map, noise_sampler, vec2(place_.x * 0.6 + p.x * 0.02, place_.y * 9.0), 1.0).y;
        grain_ = 0.80 + 0.40 * brushed;
    }
    let show = studio(sheet, eye, passing * 2.0);
    if settings.options.x < 0.5 {
        let clean = saturate(in.color.a);
        // Place on the bodywork: along it, and above the ground
        var place = vec2(0.0, -9.0);
@if(VERTEX_UVS_A)
        place = in.uv;
        // Panels meet along thin dark gaps, with an edge that catches the light
        var gap = 0.0;
        var edge = 0.0;
        if place.y > -5.0 {
            let wide = fwidth(place) + 0.0004;
            let from_seam = vec2(abs(fract((place.x + 0.27) / 0.83) - 0.5) * 0.83, abs(place.y - 0.515));
            let shown = smoothstep(vec2(0.020), vec2(0.004), wide);
            let cut = (1.0 - smoothstep(vec2(0.0035), vec2(0.0035) + wide, from_seam)) * shown;
            let lit = (1.0 - smoothstep(vec2(0.010), vec2(0.010) + wide, from_seam)) * shown;
            gap = max(cut.x, cut.y);
            edge = max(lit.x, lit.y) * (1.0 - gap);
        }
        // Dust of the road on the flanks, thrown up in fans, thicker towards the ground
        var grime = 0.0;
        if place.y > -5.0 {
            let spray = textureSampleLevel(noise_map, noise_sampler, place * vec2(0.55, 1.3) + n.xz * 0.17, 0.5);
            grime = smoothstep(0.38, 0.66, spray.x * 0.6 + spray.y * 0.4 + 0.24 * smoothstep(0.62, 0.20, place.y)) * smoothstep(0.95, 0.30, place.y) * 0.42 * (1.0 - climate.ground.y);
        }
        // Several coats deep: the colour gets purer, not paler
        // A hot red leans to crimson, never to orange
        let hot = smoothstep(0.45, 0.85, (tint.r - max(tint.g, tint.b)) / max(tint.r, 0.01));
        let pigment = pow(tint, vec3(1.15)) * mix(vec3(1.0), vec3(0.94, 0.30, 0.95), hot);
        let rich = mix(pigment, vec3(0.150, 0.118, 0.085), grime);
        // Pigment, flakes of metal under it that shine in the direction of the light, and the lacquer over both
        // In winter the splashes are snow, and some of it holds on what looks up
        // on the sides only low down, where the wheels throw it
        let held = smoothstep(0.30, 0.85, n.y);
        let thrown = smoothstep(0.42, 0.20, place.y) * step(-5.0, place.y);
        var powder = saturate(((1.0 - clean) * 1.4 * max(held, thrown) + 0.66 * smoothstep(0.55, 0.95, n.y) + 0.42 * smoothstep(0.66, 0.22, place.y) * step(0.03, place.y) * smoothstep(0.12, 0.30, max(tint.r, max(tint.g, tint.b)))) * smoothstep(0.35, 0.8, climate.ground.y));
        // in crusts with clean lacquer between them, never a veil that would turn red to pink
        let crust = textureSampleLevel(noise_map, noise_sampler, place * 1.7 + n.xz * 0.21, 0.0);
        powder = smoothstep(0.37, 0.40, powder * (0.45 + crust.x * 0.9)) * 0.92;
        // The snow thrown by the others sticks everywhere in small crusts
        let thrown_ = textureSampleLevel(noise_map, noise_sampler, place * 5.3 + n.xz * 0.37, 0.0);
        powder = max(powder, smoothstep(0.62, 0.67, thrown_.y * 0.7 + thrown_.x * 0.3) * 0.85 * step(-5.0, place.y) * smoothstep(0.35, 0.8, climate.ground.y));
        pbr_input.material.base_color = vec4(mix(rich * mix(0.24, 0.76, smoothstep(-0.5, 0.8, n.y)), vec3(0.78, 0.83, 0.90), powder), 1.0);
        pbr_input.material.metallic = 0.0;
        // Rough enough for the reflections of the screen to leave it alone: they would tear on its edges
        pbr_input.material.perceptual_roughness = mix(0.74, 0.56, clean);
        pbr_input.material.reflectance = vec3(0.12);
        // White lacquer is no metal: it takes its light from the day, and only its highlights from the studio
        let pale = smoothstep(0.35, 0.70, min(tint.r, min(tint.g, tint.b)));
        pbr_input.material.base_color *= vec4(vec3(1.0 + 0.16 * pale), 1.0);
        let flakes = mix(1.0, 0.34, pale) * rich * (world(normalize(mix(r, n, 0.35)), p, 1.0) * 0.16 + ceiling * show.x * mix(0.17, 0.10, vault) + strip * show.y * mix(0.30, 0.20, vault)) * clean;
        // The lacquer is a clean mirror laid over the pigment: the line of the trees and the clouds run along it
        var mirror = world(r, p, 0.045);
        // It shows as light crossing the paint, not as a veil of sky that would turn red to pink
        // Under a vault the lanterns are all there is to mirror
        mirror *= mix(mix(0.30, 1.25, smoothstep(0.30, 1.15, dot(mirror, vec3(0.30, 0.59, 0.11)) / max(dot(ceiling, vec3(0.30, 0.59, 0.11)), 0.001))), 1.55, vault);
        let coat = (mirror * mix(rich * 1.6 + 0.10, vec3(1.0), 0.45 + 0.55 * slant) * (0.215 + 0.80 * pow(slant, 2.8)) * mix(0.12, 1.0, clean) + strip * show.y * show.y * mix(0.40, 0.42, pale) * clean + spark * 0.30 * clean) * (1.0 - grime * 1.6);
        glow = ((flakes + coat) * (1.0 + edge * 0.7) + rich * ((lift + wash) * mix(1.0, 0.58, vault) + under * 0.45) + rim * mix(vec3(1.0), 0.25 + rich * 1.2, night)) * (1.0 - powder) * (1.0 - gap * 0.9);
        pbr_input.material.base_color *= vec4(vec3(1.0 - gap * 0.88), 1.0);
    } else if settings.options.x < 1.5 {
        // Chrome: nothing but its reflections
        let worn = saturate(max(tint.r, max(tint.g, tint.b)));
        pbr_input.material.base_color = vec4(tint * 0.10, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.60;
        pbr_input.material.reflectance = vec3(0.2);
        let bands = (ceiling * show.x * 1.15 + strip * show.y * 1.60) * mix(1.0, 1.7, night);
        let place = world(r, p, mix(0.30, 0.04, worn));
        let plain = mix(vec3(dot(place, vec3(0.30, 0.59, 0.11))), place, 0.62);
        // Steel takes a warm tone from the road and the bodies around it
        var metal = (plain * 0.42 + bands) * vec3(1.05, 1.0, 0.93) * grain_;
        // Polished steel is made of blacks as much as of whites: without them it is grey plastic
        let level = dot(metal, vec3(0.30, 0.59, 0.11)) / max(dot(ceiling, vec3(0.30, 0.59, 0.11)), 0.001);
        metal *= mix(0.15, 1.24, smoothstep(0.16, 0.92, level));
        // Oil and burnt dust stay in the hollows and low down on the engine
        if place_.y > -5.0 {
            let soot = textureSampleLevel(noise_map, noise_sampler, place_ * vec2(1.9, 1.5) + n.xy * 0.23, 0.5);
            let dirty = smoothstep(0.50, 0.70, soot.x * 0.6 + soot.y * 0.4 + 0.10 * smoothstep(0.75, 0.30, place_.y)) * 0.55;
            metal *= mix(vec3(1.0), vec3(0.42, 0.36, 0.29), dirty);
        }
        glow = metal * mix(tint * 0.92 + 0.03, vec3(0.9), fresnel) + tint * (lift * 0.25 + wash * 0.22 + spark * 0.5) + rim;
    } else if settings.options.x > 2.5 && settings.options.x < 3.5 {
        // Tinted glass: a mirror at a slant, and in front of the eye the dark of the cabin
        let shine_ = 0.07 + 0.88 * fresnel;
        veil = 0.87 + 0.12 * fresnel;
        glow = world(r, p, 0.0) * shine_ / veil + rim * 0.4;
        pbr_input.material.base_color = vec4(0.0, 0.0, 0.0, 1.0);
    } else if settings.options.x > 3.5 {
        // Rubber and dull parts: grey rather than black, with a broad sheen and the light of the place in their hollows
        // In full sun a tyre stays nearly black, and never turns brown
        let black = smoothstep(0.13, 0.05, max(tint.r, max(tint.g, tint.b)));
        pbr_input.material.base_color = vec4(tint * mix(vec3(1.0), vec3(0.36, 0.37, 0.39), black * (1.0 - 0.10 * night)), 1.0);
        // The ribs of the tread, each polished in its own way by the road
        let rib = mix(1.0, clamp(pow(tint.g / 0.066, 1.4), 0.12, 1.25), black);
        // Rolled snow stays caught in the grooves of the tread
        let caught = black * step(place_.y, -5.0) * smoothstep(0.35, 0.8, climate.ground.y) * (0.24 * smoothstep(0.62, 0.30, tint.g / 0.066) + 0.02);
        pbr_input.material.base_color = vec4(mix(pbr_input.material.base_color.rgb, vec3(0.74, 0.79, 0.86), caught), 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.72;
        // Nothing shines at the bottom of a groove: that is what draws the tread
        let worn = mix(1.0, smoothstep(0.35, 0.85, tint.g / 0.066), black);
        pbr_input.material.reflectance = vec3(0.26 * worn);
        pbr_input.specular_occlusion *= worn;
        pbr_input.diffuse_occlusion *= mix(0.35, 1.0, worn);
        glow = (tint * 1.1 + 0.006) * (lift * 1.6 + under * mix(1.0, 0.55, black)) + (tint * 1.5 + 0.022) * wash + spark * 0.11 + world(r, p, 0.55) * (0.014 + 0.115 * pow(slant, 2.6)) + (ceiling * show.x * vec3(1.05, 1.0, 0.95) * mix(0.025, 0.050, black) + strip * show.y * 0.030) * rib * rib + rim * mix(0.34, 0.15, night);
        glow *= mix(0.32, 1.08, worn) * mix(1.0, 0.66, black * max(vault, 0.85 * climate.ground.y)) * mix(1.0, 0.64, black);
    } else {
        // Struck gold: polished reliefs, duller hollows
        pbr_input.material.base_color = vec4(vec3(1.0, 0.56, 0.10) * tint * 0.42, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.58;
        pbr_input.material.reflectance = vec3(0.35);
        let metal = mix(vec3(1.0, 0.62, 0.16), vec3(1.0, 0.92, 0.66), fresnel);
        glow = (world(r, p, 0.22) * 0.80 + settings.options.z) * metal * tint;
    }
    // The light of the day stops at the mouth of the tunnel
    pbr_input.diffuse_occlusion *= 1.0 - 0.88 * vault;
    pbr_input.specular_occlusion *= 1.0 - vault;
    pbr_input.N = n;
    glow *= steady;
    // and the lanterns behind it would burn its red to salmon
    pbr_input.material.base_color *= vec4(vec3(mix(1.0, steady * steady, 0.9)), 1.0);
    pbr_input.material.emissive = vec4(glow * view.exposure, 0.0);

@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    if settings.options.x > 2.5 && settings.options.x < 3.5 {
        out.color = main_pass_post_lighting_processing(pbr_input, vec4(glow * view.exposure, veil));
        return out;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    return out;
}
}
