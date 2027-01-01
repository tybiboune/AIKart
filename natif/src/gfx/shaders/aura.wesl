// Things made of light: shield bubble, magnet waves, ghost of the best lap.

import bevy_pbr::render::mesh_view_bindings::{view, globals};
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::view_transformations::depth_ndc_to_view_z;
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

struct AuraSettings {
    /// rgb: light (cd/m2), a: how much it hides what is behind
    color: vec4<f32>,
    /// x: 0 bubble, 1 hologram, 2 plain light; y: strength 0..1
    options: vec4<f32>,
}
@group(3) @binding(0) var<uniform> settings: AuraSettings;

/// Distance to the edge of the cell in a honeycomb
fn honeycomb(p: vec2<f32>) -> f32 {
    let s = vec2(1.0, 1.7320508);
    let a = (fract(p / s) - 0.5) * s;
    let b = (fract(p / s + 0.5) - 0.5) * s;
    let q = abs(select(b, a, dot(a, a) < dot(b, b)));
    return 0.5 - max(dot(q, s * 0.5), q.x);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let to_eye = normalize(view.world_position - in.world_position.xyz);
    let n = normalize(in.world_normal);
    let facing = abs(dot(n, to_eye));
    var rim = pow(1.0 - facing, 2.6);
    let time = globals.time;
    var light = 1.0;
    var cover = settings.color.a;
    if settings.options.x < 0.5 {
        // The kart stays in full view: the light keeps to the outline
        rim = pow(1.0 - facing, 7.0);
        // Cells that light up as a wave runs over the bubble
        let place = vec2(atan2(n.x, n.z) * 3.2, n.y * 5.0);
        let edge = 1.0 - smoothstep(0.02, 0.09, honeycomb(place * 1.4));
        let wave = pow(0.5 + 0.5 * sin(n.y * 5.0 - time * 5.0), 6.0);
        let side = smoothstep(0.85, 0.25, facing);
        // Two lights in the glass, above on the left and low on the right, and currents that run in its thickness
        let aside = normalize(cross(vec3(0.0, 1.0, 0.0), to_eye));
        let high = pow(saturate(dot(n, normalize(to_eye * 0.72 - aside * 0.52 + vec3(0.0, 0.62, 0.0)))), 90.0);
        let low = pow(saturate(dot(n, normalize(to_eye * 0.60 + aside * 0.66 - vec3(0.0, 0.22, 0.0)))), 50.0);
        let stream = 0.5 + 0.5 * sin(n.y * 9.0 + sin(n.x * 5.0 + time * 1.3) * 2.0 - time * 2.2);
        let skin = smoothstep(0.96, 0.30, facing);
        light = rim * 1.15 + edge * (0.05 + 0.45 * wave) * (0.10 + 0.6 * side) + skin * (0.035 + 0.07 * stream * stream) + high * 0.55 + low * 0.22 + 0.004;
        cover = cover * (rim * 0.35 + edge * side * 0.12 + high * 0.3);
    } else if settings.options.x < 1.5 {
        let lines = 0.72 + 0.28 * sin(in.world_position.y * 70.0 - time * 9.0);
        light = (0.10 + rim * 0.95) * lines;
        cover = cover * (0.35 + rim * 0.65);
    } else {
        // A wave of light: bright along its heart, melting on both sides, and running round
        let heart = facing * facing * facing;
        let run = 0.45 + 0.55 * sin(atan2(in.world_position.x, in.world_position.y + in.world_position.z) * 3.0 + time * 9.0);
        light = heart * mix(0.25, 1.0, run * run);
        cover = cover * heart * 0.35;
    }
    // The bubble of a rival right against the camera must not cover the picture
    let near = smoothstep(2.2, 4.5, length(view.world_position - in.world_position.xyz));
    var k = settings.options.y * near;
@if(DEPTH_PREPASS) {
    // The glass thins out in front of the tyres and the paint it almost touches: they stay solid and dark
    if settings.options.x < 0.5 {
        let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
        let here = -depth_ndc_to_view_z(in.position.z);
        k *= mix(0.10, 1.0, smoothstep(0.05, 1.5, behind - here));
    }
}
    return vec4(settings.color.rgb * light * view.exposure * k, cover * k);
}
