// Volumetric clouds, marched on a dome behind the scenery and lit through by the sun.

import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};
import bevy_pbr::render::forward_io::VertexOutput;
import package::gfx::shaders::common::{storm_place, storm_sky};

struct CloudSettings {
    /// x: cover 0..1, y: density, z: altitude of the base, w: thickness
    layer: vec4<f32>,
    /// xy: drift in metres, z: darkness of the base in a storm, w: lightning
    drift: vec4<f32>,
    /// rgb: light of the sky on the clouds (cd/m2), w: high haze (cirrus)
    ambient: vec4<f32>,
    /// rgb: colour of the sun at the clouds' altitude, w: number of steps
    sun: vec4<f32>,
    /// x: night 0..1, y: overcast 0..1, z: part of the sky taken away by the polarising filter, w: storm by day 0..1
    night: vec4<f32>,
    /// rgb: light of the sun spread by the mist (cd/m2), w: thickness of the mist 0..1
    mist: vec4<f32>,
    /// rgb: colour of the haze at the horizon (cd/m2), w: its share
    haze: vec4<f32>,
}

@group(3) @binding(0) var shape_map: texture_3d<f32>;
@group(3) @binding(1) var shape_sampler: sampler;
@group(3) @binding(2) var detail_map: texture_3d<f32>;
@group(3) @binding(3) var noise_map: texture_2d<f32>;
@group(3) @binding(4) var<uniform> settings: CloudSettings;
@group(3) @binding(5) var heap_map: texture_2d<f32>;
@group(3) @binding(6) var heap_sampler: sampler;
@group(3) @binding(7) var veil_map: texture_2d<f32>;

const PLANET: f32 = 6360000.0;

/// Distance to a sphere of a given altitude around the planet, from near the ground
fn shell(dir: vec3<f32>, altitude: f32) -> f32 {
    let b = PLANET * dir.y;
    let c = -(2.0 * PLANET * altitude + altitude * altitude);
    return -b + sqrt(max(b * b - c, 0.0));
}

/// Cumulus of fine weather: each one rises from its own footprint on a common flat floor, the taller the wider,
/// and swells into round heads. A map gathers them in banks where one great cloud rules over the small ones.
fn cumulus(q: vec3<f32>, height: f32, detailed: bool) -> f32 {
    // Only its broad lines: its grain would raise a needle of cloud over every bright point
    let map = textureSampleLevel(noise_map, shape_sampler, q.xz / 23000.0, 4.5);
    let bank = smoothstep(0.43, 0.61, map.x * 0.7 + map.y * 0.3);
    // Heads upon heads: 900 m, 500 m, then the cauliflower
    // The noise is stretched upwards: heads stay as wide as they are tall, and never rise in needles
    let r = q * vec3(1.0, 1.7, 1.0);
    let heads = textureSampleLevel(shape_map, shape_sampler, r / 3900.0, 0.0).r;
    // The flanks swell and draw back as they rise: no wall stands straight above its footprint
    let foot_at = q.xz + (heads - 0.42) * vec2(1500.0, -1200.0) * smoothstep(0.05, 0.45, height);
    let cell = textureSampleLevel(shape_map, shape_sampler, vec3(foot_at.x / 10500.0, 0.37, foot_at.y / 8000.0), 0.0).r;
    let least = mix(0.64, 0.33, bank) - (settings.layer.x - 0.4) * 0.45;
    let foot = saturate((cell - least) / 0.34);
    if foot <= 0.0 { return 0.0; }
    // A dome over its footprint: a narrow foot cannot carry a tower
    // Its edge comes down to the floor: cut off at half height, it would stand there like a wall
    let crest = pow(saturate((foot - 0.30) / 0.70), 0.62) * mix(0.20, 0.66, bank * bank) + 0.03;
    if height > crest + 0.22 { return 0.0; }
    let knobs = textureSampleLevel(shape_map, shape_sampler, r.zxy / 1500.0, 0.0).r;
    var e = min(foot * 2.4, (crest - height) * 4.6) + (heads - 0.42) * 0.95 + (knobs - 0.42) * 0.90;
    // Crumbs of cloud are smaller than the stride of the ray and would only sparkle
    e -= 3.4 * smoothstep(0.72, 0.30, foot) + 0.9 * smoothstep(0.62, 0.25, foot) * smoothstep(0.10, 0.45, height);
    if e <= 0.0 { return 0.0; }
    if detailed {
        let f = textureSampleLevel(detail_map, shape_sampler, q / 1050.0 + vec3(0.0, globals.time * 0.003, 0.0), 0.0).r;
        let g = textureSampleLevel(detail_map, shape_sampler, q.yzx / 330.0, 0.0).r;
        let h = textureSampleLevel(detail_map, shape_sampler, q.zxy / 115.0, 0.0).r;
        // Seen from below the edges are frayed: shreds hang there, the floor is never a clean cut
        let under = smoothstep(0.30, 0.02, height);
        e -= ((1.0 - f) * (1.02 + under * 0.50) + (1.0 - g) * (0.84 + under * 0.20) + (1.0 - h) * 0.42) * (1.0 - saturate(e * 0.52) * mix(0.86, 0.66, under));
        e *= smoothstep(0.0, 0.05, height - (1.0 - f) * 0.07);
        // Thin at its edge, where the sky shows through: a cloud as dense there as in its heart looks like plaster
        let body = smoothstep(0.0, mix(1.30, 1.50, under), e);
        return body * sqrt(body) * settings.layer.y * 0.95;
    }
    // The floor is level: the air condenses at one height
    e *= smoothstep(0.0, 0.045, height);
    return smoothstep(0.0, 0.55, e) * settings.layer.y * 1.25;
}

/// Cumulus of fine weather, sculpted beforehand: three rows of them around the horizon, the nearer the higher and the wider.
/// Nobody ever drives round a cloud, so a picture is enough, as long as the sun falls on it from the right side.
fn heaps(dir: vec3<f32>, sun: vec3<f32>, pixel: f32) -> vec4<f32> {
    let turn = atan2(dir.x, dir.z) / 6.2831853 + 0.5;
    let rise = asin(clamp(dir.y, -1.0, 1.0));
    let ragged = textureSampleLevel(noise_map, shape_sampler, vec2(turn * 23.0, rise * 3.6), 0.0).xy - 0.5;
    var sum = vec4(0.0);
    for (var k = 0; k < 3; k++) {
        let row = f32(k);
        let count = array<f32, 3>(21.0, 13.0, 8.0)[k];
        let place = fract(turn + settings.drift.x / (2400000.0 - row * 700000.0) + row * 0.137) * count;
        let cell = floor(place);
        let a = fract(sin(vec3(cell + row * 31.0 + 1.0) * vec3(12.9898, 78.233, 37.719)) * 43758.547);
        let b = fract(a * vec3(97.31, 41.17, 61.93));
        if a.x > settings.layer.x * array<f32, 3>(2.2, 1.55, 1.35)[k] { continue; }
        let step_ = 6.2831853 / count;
        let wide = step_ * mix(0.62, 0.97, b.x);
        let slack = (1.0 - wide / step_) * (b.y - 0.5);
        let floor_ = array<f32, 3>(0.030, 0.085, 0.205)[k] + a.y * array<f32, 3>(0.030, 0.065, 0.150)[k];
        // From left to right as one looks at it, and up from its flat floor
        let off = (fract(place) - 0.5 - slack) * step_;
        let flat_ = max(length(dir.xz), 0.001) * max(cos(off), 0.05);
        var at = vec2(0.5 - tan(clamp(off, -1.2, 1.2)) / wide, 0.856 - (dir.y / flat_ - tan(floor_)) / (wide * 0.625));
        at += ragged * vec2(0.010, 0.016);
        if at.x < 0.006 || at.x > 0.994 || at.y < 0.008 || at.y > 0.990 { continue; }
        let mirrored = b.z > 0.5;
        if mirrored { at.x = 1.0 - at.x; }
        // The great ones close by, all kinds further on
        let kind = floor(a.z * select(8.0, 6.0, k == 2));
        let uv = (vec2(kind % 4.0, floor(kind / 4.0)) + at) / 4.0;
        let level = max(log2(pixel / wide * 512.0), 0.0);
        let one = textureSampleLevel(heap_map, heap_sampler, uv, level);
        if one.a < 0.004 { continue; }
        let two = textureSampleLevel(heap_map, heap_sampler, uv + vec2(0.0, 0.5), level);
        let ahead = normalize(vec2(dir.x, dir.z));
        let across = dot(sun.xz, vec2(-ahead.y, ahead.x)) * select(1.0, -1.0, mirrored);
        let beyond = dot(sun.xz, ahead);
        var share = vec4(max(-across, 0.0), max(across, 0.0), max(-beyond, 0.0), max(beyond, 0.0));
        let above = max(sun.y - 0.35, 0.08) * 0.8;
        // Water drops pass the light on to each other: the small hollows fill, only the great ones stay grey
        let wide_one = textureSampleLevel(heap_map, heap_sampler, uv, level + 3.0);
        let wide_two = textureSampleLevel(heap_map, heap_sampler, uv + vec2(0.0, 0.5), level + 3.0);
        let a1 = mix(one.rgb, wide_one.rgb, 0.55);
        let a2 = mix(two.rg, wide_two.rg, 0.55);
        let lit = (a1.r * share.x + a1.g * share.y + a2.r * share.z + a2.g * share.w + a1.b * above) / (dot(share, vec4(1.0)) + above);
        // Thin at its rim, a cloud in front of the sun is edged with light
        let c = max(dot(dir, sun), 0.0);
        let rim = one.a * (1.0 - one.a) * 4.0 * pow(c, 10.0);
        let shade = settings.ambient.rgb * (0.46 + 0.95 * one.b) ;
        // Its floor lies in the shade of all that stands above
        let foot = mix(0.62, 1.0, smoothstep(0.88, 0.48, at.y));
        let light = settings.sun.rgb * (lit * mix(0.40, 0.30, c) * foot + rim * 0.55) + shade * mix(0.86, 1.0, foot);
        let far = array<f32, 3>(0.66, 0.86, 1.0)[k] * smoothstep(0.0, 0.05, dir.y);
        // The air eats away the rim: a clean outline would look like scissors
        let heart = textureSampleLevel(heap_map, heap_sampler, uv, level + 3.2).a;
        let ends = smoothstep(0.0, 0.07, at.x) * smoothstep(1.0, 0.93, at.x);
        let cover = one.a * ends * mix(0.12, 1.0, smoothstep(0.36, 1.02, heart + ragged.y * 0.7)) * far * mix(1.0, 0.72, settings.night.x);
        sum = vec4(light * cover + sum.rgb * (1.0 - cover), cover + sum.a * (1.0 - cover));
    }
    return sum;
}

/// Ice clouds, drawn beforehand: two rows of wisps, feathers and scales, far above the heaps
fn veils(dir: vec3<f32>, pixel: f32) -> f32 {
    let turn = atan2(dir.x, dir.z) / 6.2831853 + 0.5;
    let rise = asin(clamp(dir.y, -1.0, 1.0));
    var sum = 0.0;
    for (var k = 0; k < 2; k++) {
        let row = f32(k);
        let count = 6.0 - row;
        let place = fract(turn + settings.drift.x / 5200000.0 + row * 0.27) * count;
        let cell = floor(place);
        let a = fract(sin(vec3(cell + row * 19.0 + 3.0) * vec3(12.9898, 78.233, 37.719)) * 43758.547);
        if a.x > 0.82 { continue; }
        let middle = 0.34 + row * 0.34 + (a.y - 0.5) * 0.16;
        let wide = 6.2831853 / count * mix(0.85, 1.0, a.z) * max(cos(middle), 0.2);
        let off = (fract(place) - 0.5) * 6.2831853 / count * max(cos(rise), 0.1);
        var at = vec2(0.5 - off / wide, 0.5 - (rise - middle) / (wide * 0.5));
        if at.x < 0.01 || at.x > 0.99 || at.y < 0.01 || at.y > 0.99 { continue; }
        let kind = floor(fract(a.x * 7.7 + a.z) * 7.99);
        let uv = (vec2(kind % 2.0, floor(kind * 0.5)) + at) / vec2(2.0, 4.0);
        sum += textureSampleLevel(veil_map, heap_sampler, uv, max(log2(pixel / wide * 512.0), 0.0)).r;
    }
    return sum;
}

fn density(p: vec3<f32>, height: f32, detailed: bool) -> f32 {
    let drift = settings.drift.xy;
    let q = vec3(p.x + drift.x, p.y, p.z + drift.y);
    if settings.night.y < 0.35 { return cumulus(q, height, detailed); }
    let map = textureSampleLevel(noise_map, shape_sampler, q.xz / 21000.0, 3.0);
    let local = smoothstep(0.32, 0.68, map.x * 0.7 + map.y * 0.3);
    // In fine weather they gather in banks, with wide clear sky between them
    let cover = settings.layer.x * mix(mix(0.40, 1.52, local), mix(0.62, 1.25, local), settings.night.y);
    // Flat base, rounded top
    let profile = smoothstep(0.0, 0.1, height) * smoothstep(1.0, 0.35, height);
    let large = textureSampleLevel(shape_map, shape_sampler, q / 6100.0, 0.0).r;
    let billow = textureSampleLevel(shape_map, shape_sampler, q.zyx / 1900.0, 0.0).r;
    let base = large * 0.72 + billow * 0.28;
    var d = saturate((base * profile - (1.0 - cover)) / max(cover, 0.05));
    if d <= 0.0 { return 0.0; }
    if detailed {
        let e = textureSampleLevel(detail_map, shape_sampler, q / 900.0 + vec3(0.0, globals.time * 0.004, 0.0), 0.0).r;
        let f = textureSampleLevel(detail_map, shape_sampler, q.yzx / 270.0, 0.0).r;
        let g = textureSampleLevel(detail_map, shape_sampler, q.zxy / 105.0, 0.0).r;
        let billows = e * 0.52 + f * 0.31 + g * 0.17;
        // The base is torn into wisps, the top keeps its round billows
        let torn = mix(billows, 1.0 - billows, smoothstep(0.25, 0.0, height) * 0.6);
        d = saturate(d - (1.0 - torn) * 1.25 * (1.0 - d * 0.75));
    }
    return smoothstep(0.0, 0.55, d) * settings.layer.y;
}

fn henyey(c: f32, g: f32) -> f32 {
    let k = 1.0 + g * g - 2.0 * g * c;
    return (1.0 - g * g) / (12.566371 * k * sqrt(k));
}

/// Stars: at most one per cell of the sky, a few bright ones, slightly coloured and twinkling
fn stars(dir: vec3<f32>) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var k = 0; k < 2; k++) {
        let q = dir * (150.0 + f32(k) * 130.0);
        let cell = floor(q);
        let a = fract(sin(dot(cell, vec3(127.1, 311.7, 74.7))) * 43758.547);
        let b = fract(sin(dot(cell, vec3(269.5, 183.3, 246.1))) * 28001.83);
        let c = fract(sin(dot(cell, vec3(113.5, 271.9, 124.6))) * 15731.74);
        if a < 0.86 { continue; }
        let away = length(fract(q) - 0.25 - vec3(b, c, fract(a * 71.0)) * 0.5);
        let size = 0.2 + 0.1 * pow(c, 6.0);
        let twinkle = 0.75 + 0.25 * sin(globals.time * (2.0 + b * 4.0) + c * 40.0);
        sum += mix(vec3(1.0, 0.82, 0.66), vec3(0.7, 0.83, 1.0), b) * smoothstep(size, size * 0.25, away) * (0.25 + 5.0 * pow(c, 8.0)) * twinkle;
    }
    return sum;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position);
    if dir.y < 0.004 { discard; }
    let base = settings.layer.z;
    let thick = settings.layer.w;
    let t0 = shell(dir, base);
    let t1 = shell(dir, base + thick);
    let sun = lights.directional_lights[0].direction_to_light;
    let c = dot(dir, sun);

    // Interleaved noise that turns every frame: the temporal filter averages it out
    let pixel = in.position.xy + 5.588238 * f32(globals.frame_count % 64u);
    let jitter = fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));

    let steps = i32(settings.sun.w);
    let span = min(t1 - t0, 14000.0);
    let dt = span / f32(steps);
    var t = t0 + dt * jitter;
    var transmittance = 1.0;
    var light = vec3(0.0);
    var weighted = 0.0;
    var weight = 0.0;
    let phase = mix(henyey(c, 0.72), henyey(c, -0.2), 0.42);
    let fair = settings.night.y < 0.35;
    let sculpted = heaps(dir, sun, max(length(dpdx(dir)), length(dpdy(dir))));
    if !fair && t0 < 60000.0 {
        // Long strides through the clear air, short ones inside the clouds, where every billow counts
        var stride = dt;
        var clear = 0;
        // Light of the sky, kept from one step to the next: a value that jumped inside a cloud drew rings on it
        var open = 1.0;
        for (var i = 0; i < steps * 3; i++) {
            if t > t0 + span { break; }
            let p = dir * t;
            let up = length(p + vec3(0.0, PLANET, 0.0)) - PLANET;
            let h = saturate((up - base) / thick);
            // The plain shape of a cloud holds all its shreds: once inside, the ray walks in short strides whatever it
            // meets. In long ones it would hit or miss them at random, and comb their edges
            let hull = density(p, h, false);
            var d = 0.0;
            if hull > 0.00002 && stride < dt { d = density(p, h, true); }
            if hull <= 0.00002 {
                clear += 1;
                if clear > 2 { stride = dt; }
            } else if stride < dt && d <= 0.00002 {
                clear = 0;
            } else if stride == dt {
                stride = dt * 0.27;
                clear = 0;
                t -= dt * 0.73;
                continue;
            } else {
                clear = 0;
                // Light left after crossing the cloud towards the sun
                var depth = 0.0;
                // Two places are enough under a closed sky, where nothing casts a shadow with an edge
                var reach = 120.0;
                for (var k = 0; k < 2; k++) {
                    let q = p + sun * reach;
                    let hq = saturate((length(q + vec3(0.0, PLANET, 0.0)) - PLANET - base) / thick);
                    depth += density(q, hq, false) * reach * 1.6;
                    reach *= 3.8;
                }
                // Several orders of scattering, each softer and going deeper
                var scatter = 0.0;
                var a = 1.0;
                var e = 1.0;
                for (var k = 0; k < 3; k++) {
                    scatter += a * exp(-depth * e) * mix(0.0796, phase, e);
                    a *= 0.56;
                    e *= 0.30;
                }
                let powder = 1.0 - exp(-depth * 1.6 - d * 90.0);
                let sunlit = settings.sun.rgb * scatter * mix(1.0, powder, 0.55) * 2.9;
                // The hollows between the heads see less of the sky
                // What stands above, and between the eye and the sky, models the heads that turn their back to the sun
                if settings.night.y < 0.35 && transmittance > 0.12 {
                    let toward = normalize(vec3(0.0, 1.0, 0.0) - dir * 0.7 + sun * 0.4);
                    var cover = 0.0;
                    for (var k = 0; k < 2; k++) {
                        let q = p + toward * (110.0 + f32(k) * 250.0);
                        let hq = saturate((length(q + vec3(0.0, PLANET, 0.0)) - PLANET - base) / thick);
                        cover += density(q, hq, false) * (120.0 + f32(k) * 180.0);
                    }
                    open = (0.82 + 0.72 * exp(-cover * 0.42)) * (0.80 + 0.20 * exp(-d * 60.0));
                }
                let sky = settings.ambient.rgb * mix(mix(0.92, 0.42, settings.night.y), mix(1.18, 1.0, settings.night.y), h) * (1.0 - settings.drift.z * 0.55 * (1.0 - h)) * open;
                let glow = vec3(0.75, 0.82, 1.0) * settings.drift.w * (1.0 - h * 0.5);
                let through = exp(-d * stride);
                let captured = transmittance * (1.0 - through);
                light += (sunlit + sky + glow) * captured;
                weighted += t * captured;
                weight += captured;
                transmittance *= through;
                if transmittance < 0.07 { break; }
            }
            t += stride;
        }
    }
    // High ice clouds: thin streaks
    let tc = shell(dir, 9000.0);
    let pc = (dir * tc).xz + settings.drift.xy * 0.6;
    let streak = textureSampleLevel(noise_map, shape_sampler, vec2(pc.x / 46000.0, pc.y / 15000.0), 0.0);
    let wisps = textureSampleLevel(noise_map, shape_sampler, pc / 9000.0, 1.0);
    let drawn = veils(dir, max(length(dpdx(dir)), length(dpdy(dir)))) * 3.0;
    let cirrus = (smoothstep(0.5, 0.85, streak.x * 0.75 + wisps.y * 0.3) * 0.28 + drawn) * settings.ambient.w * smoothstep(0.02, 0.2, dir.y);
    let ice = (settings.sun.rgb * (0.06 + henyey(c, 0.7) * 0.5) + settings.ambient.rgb * 0.5) * cirrus * transmittance;

    var alpha = 1.0 - transmittance;
    // The air in front of distant clouds takes them back into the haze
    let distance = select(t0, weighted / max(weight, 0.0001), weight > 0.0);
    let haze = exp(-distance / 32000.0) * smoothstep(0.004, 0.05, dir.y);
    light = (light + ice) * haze;
    alpha = saturate((alpha + cirrus * 0.35 * transmittance)) * haze;
    if fair {
        light = sculpted.rgb + light * (1.0 - sculpted.a);
        alpha = sculpted.a + alpha * (1.0 - sculpted.a);
    }
    // Covered sky: an even veil closes the gaps between the clouds
    let veil = settings.night.y * 0.94 * (1.0 - alpha);
    let shade = 0.8 + 0.35 * textureSampleLevel(noise_map, shape_sampler, pc / 30000.0, 0.0).x;
    light += settings.ambient.rgb * mix(1.15, 0.7, settings.drift.z) * shade * veil;
    alpha += veil;
    // A storm has its own light: dark decks and cold gaps, over the relief of the clouds
    let storm = settings.night.w;
    if storm > 0.0 {
        let at = storm_place(dir) + settings.drift.xy / 90000.0;
        let broad = textureSampleLevel(noise_map, shape_sampler, at, 0.0);
        let fine = textureSampleLevel(noise_map, shape_sampler, at * 3.0, 0.0);
        let relief = clamp(dot(light, vec3(0.333)) / max(dot(settings.ambient.rgb, vec3(0.333)) * 0.75, 1.0), 0.45, 1.7);
        let own = settings.ambient.rgb * storm_sky(dir, broad, fine, sun) * mix(1.0, relief, 0.75) + vec3(0.75, 0.82, 1.0) * settings.drift.w * 0.35;
        light = mix(light, own * alpha, storm);
    }
    // In the mist the sky is one bright sheet, gold around a pale disc
    if settings.mist.w > 0.0 {
        let near = max(c, 0.0);
        let glow = 0.42 * pow(0.5 + 0.5 * c, 3.0) + pow(near, 9.0) + 0.9 * pow(near, 70.0) + 7.0 * smoothstep(0.99972, 0.99986, c);
        light = mix(light, settings.ambient.rgb * mix(1.13, 0.98, smoothstep(0.08, 0.7, dir.y)) * mix(vec3(0.86, 0.95, 1.08), vec3(1.0), smoothstep(-0.8, 0.5, c)) * alpha, settings.mist.w);
        light += settings.mist.rgb * glow * alpha;
    }
    // Rain and snow close the horizon: the summits melt into the same grey as the foot of the sky
    if settings.haze.w > 0.0 {
        let torn = textureSampleLevel(noise_map, shape_sampler, vec2(atan2(dir.x, dir.z) * 0.9, dir.y * 2.6) + settings.drift.xy / 60000.0, 0.0);
        let low = smoothstep(0.44, 0.05, dir.y + (torn.x - 0.5) * 0.34) * settings.haze.w;
        light = mix(light, settings.haze.rgb, low);
        alpha = mix(alpha, 1.0, low);
    }
    // As with a filter on the lens, the open sky gets deeper with height while the clouds stay bright
    alpha += settings.night.z * smoothstep(0.0, 0.45, dir.y) * (1.0 - alpha);
    // A night is not black: deep blue, a little lighter towards the horizon
    if settings.night.x > 0.0 {
        let night = settings.night.x;
        light += vec3(0.050, 0.110, 0.40) * night * (0.50 + 1.1 * pow(1.0 - saturate(dir.y), 4.0)) * mix(1.0, 0.75, settings.night.y);
        light += stars(dir) * night * (1.0 - alpha) * smoothstep(0.02, 0.20, dir.y) * 1.5;
        // The moon: a disc larger than life with its seas, a halo in the damp air, and silver on the clouds around it
        let near = max(c, 0.0);
        let across = normalize(cross(sun, vec3(0.0, 1.0, 0.0)));
        let on = vec2(dot(dir, across), dot(dir, cross(across, sun))) / 0.0165;
        let r = length(on);
        let seas = textureSampleLevel(noise_map, shape_sampler, on * 0.055 + vec2(0.31, 0.62), 0.0);
        let disc = smoothstep(1.0, 0.90, r) * step(0.0, c);
        let face = mix(0.42, 1.0, smoothstep(0.36, 0.60, seas.x * 0.7 + seas.y * 0.3)) * (1.0 - 0.25 * r * r);
        let mask = 1.0 - alpha * 0.82;
        light += vec3(0.96, 0.98, 1.0) * 9.0 * disc * face * mask * night;
        light += vec3(0.42, 0.62, 1.10) * (0.85 * pow(near, 260.0) + 0.42 * pow(near, 26.0) + 0.10 * pow(near, 5.0)) * (0.45 + 0.9 * alpha) * night;
        alpha = max(alpha, disc * night);
    }
    return vec4(light * view.exposure, alpha);
}
