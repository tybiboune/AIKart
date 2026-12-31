// Things made of light: shield bubble, magnet waves, ghost of the best lap.

import bevy_pbr::render::mesh_view_bindings::{view, globals};
import bevy_pbr::render::forward_io::VertexOutput;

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
        light = rim * 1.15 + edge * (0.03 + 0.35 * wave) * (0.06 + 0.6 * side) + 0.004;
        cover = cover * (rim * 0.35 + edge * side * 0.12);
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
    let k = settings.options.y * near;
    return vec4(settings.color.rgb * light * view.exposure * k, cover * k);
}
