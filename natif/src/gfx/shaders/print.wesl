// The print: black point, white point and colour of the finished picture, after the tone curve.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Print {
    /// x: what becomes black, y: what becomes white (as displayed), z: colour, w: weight of the pass
    levels: vec4<f32>,
}
@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> print: Print;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let raw = textureSampleLevel(screen, screen_sampler, in.uv, 0.0);
    // As the eye reads it, not as light
    let shown = pow(max(raw.rgb, vec3(0.0)), vec3(1.0 / 2.2));
    var c = (shown - print.levels.x) / (print.levels.y - print.levels.x);
    // Both ends bend instead of being cut
    c = 0.5 * (c + sqrt(c * c + 0.0016));
    let rest = 1.0 - c;
    c = 1.0 - 0.5 * (rest + sqrt(rest * rest + 0.0010));
    let l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    c = mix(vec3(l), c, print.levels.z);
    // The shade leans to the blue of the sky, and the lights keep their warmth without yellowing the whites
    let shade = smoothstep(0.52, 0.08, l);
    c = clamp(c * mix(vec3(0.988, 1.0, 1.030), vec3(0.935, 0.992, 1.105), shade), vec3(0.0), vec3(1.0));
    return vec4(mix(raw.rgb, pow(c, vec3(2.2)), print.levels.w), raw.a);
}
