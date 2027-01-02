// Rain and snow: a box of drops that always surrounds the camera. Each drop wraps around the box,
// so nothing has to be created or moved on the processor.
// position.xy: corner of the drop (-1..1), colour: random place in the box and rank

import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};
import bevy_pbr::render::view_transformations::position_world_to_clip;

struct RainSettings {
    /// x: share of the drops that fall, y: snow 0..1, z: side of the box, w: brightness of the sky (cd/m2)
    fall: vec4<f32>,
    /// xyz: wind, w: unused
    wind: vec4<f32>,
    /// xyz: speed of the camera
    speed: vec4<f32>,
}
@group(3) @binding(0) var<uniform> settings: RainSettings;

struct Drop {
    @location(0) position: vec3<f32>,
    @location(5) random: vec4<f32>,
}
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) alpha: f32,
}

@vertex
fn vertex(in: Drop) -> Out {
    var out: Out;
    let snow = settings.fall.y;
    let side = settings.fall.z;
    let time = globals.time;
    var velocity = settings.wind.xyz + vec3(0.0, mix(-13.0 - in.random.w * 3.0, -1.3 - in.random.w * 1.3, snow), 0.0);
    var place = in.random.xyz * side + velocity * time;
    // Flakes wander
    place += vec3(sin(time * 1.3 + in.random.x * 60.0), 0.0, cos(time * 1.1 + in.random.y * 60.0)) * 0.7 * snow;
    let eye = view.world_position;
    let centre = (fract((place - eye) / side) - 0.5) * side + eye;

    // A drop is seen as the line it draws while the shutter is open
    let relative = velocity - settings.speed.xyz * 0.24;
    let to = centre - eye;
    let distance = max(length(to), 0.01);
    // Flakes draw short lines at speed, long ones in a gale: never round dots
    let gale = snow * smoothstep(4.0, 9.0, length(settings.wind.xyz));
    let streak = relative * mix(0.024, 0.013 + 0.010 * gale, snow);
    let along = normalize(relative);
    let across = normalize(cross(along, to / distance));
    // Flakes of every size, a few big ones made of many
    let grown = 0.009 + 0.004 * gale + 0.014 * pow(fract(in.random.y * 13.7 + in.random.z * 5.3), 3.0);
    let thin = max(mix(0.0030, grown, snow), distance * mix(0.00062, 0.0011, snow));
    let half = max(length(streak) * 0.5, thin);
    let world = centre + along * in.position.y * half + across * in.position.x * thin;
    out.position = position_world_to_clip(world);
    out.corner = in.position.xy;
    let rank = fract(in.random.w * 7.31 + in.random.x * 3.1);
    let shown = step(rank, settings.fall.x);
    out.alpha = shown * smoothstep(mix(1.0, 0.5, snow), mix(3.6, 1.6, snow), distance) * smoothstep(side * 0.5, side * 0.32, distance) * mix(0.42, 1.0, snow);
    // Close to the eye a flake is out of focus: a pale veil, never a white oval
    out.alpha *= mix(1.0, mix(0.22, 1.0, smoothstep(2.0, 7.5, distance)), snow);
    if shown < 0.5 { out.position = vec4(0.0, 0.0, -1.0, 1.0); }
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let snow = settings.fall.y;
    let line = (1.0 - abs(in.corner.x)) * (1.0 - in.corner.y * in.corner.y);
    let flake = smoothstep(1.0, 0.2, length(in.corner));
    let alpha = mix(line, flake, snow) * in.alpha;
    let light = settings.fall.w * view.exposure;
    return vec4(vec3(0.82, 0.88, 0.96) * light * alpha, alpha * mix(0.45, 0.85, snow));
}
