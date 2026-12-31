//! The event around the race: start gantry and its lights, stands and their crowd, flags,
//! boards in the sharp bends, wind turbines on the hills, balloons on calm days.

use super::kart::{Finish, Finishes};
use super::shape::Shape;
use crate::game::{Level, Race};
use aikart_sim::noise::{lerp, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::track::SHOULDER_WIDTH;
use aikart_sim::world::Phase;
use bevy::light::NotShadowCaster;
use bevy::material::OpaqueRendererMethod;
use aikart_sim::terrain::WATER_LEVEL;
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

/// People who jump when a kart goes by
#[derive(Component)]
pub(crate) struct Crowd {
    home: Vec3,
    phase: f32,
}
#[derive(Component)]
pub(crate) struct StartLamp(usize);
#[derive(Component)]
pub(crate) struct Rotor(f32);
#[derive(Component)]
pub(crate) struct Balloon {
    home: Vec3,
    phase: f32,
}
#[derive(Component)]
pub(crate) struct Flag;

fn rgb(r: f32, g: f32, b: f32) -> Vec4 {
    Vec4::new(r, g, b, 1.0)
}
fn block(size: Vec3, at: Vec3, color: Vec4) -> Shape {
    Shape::rounded_box(size, (size.min_element() * 0.2).min(0.04)).tinted(color).moved(Transform::from_translation(at))
}
fn pole(a: Vec3, b: Vec3, r: f32, color: Vec4) -> Shape {
    Shape::tube(&[a, b], |_| r, 8).tinted(color)
}
/// Turns the +Z side of a model towards a direction
fn facing(at: Vec3, front: Vec3) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(front.x.atan2(front.z)))
}

/// Distance from the line to the gantry
pub const GANTRY: f32 = 15.0;
pub const STAND: Vec3 = Vec3::new(24.0, 0.0, 7.0);
const ROWS: usize = 6;

/// Where the stands fit: beside the first straight, on ground that is not too steep
pub fn stands(race: &Race) -> Vec<Transform> {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    if track.arena {
        return vec![];
    }
    let reach = track.width() / 2.0 + SHOULDER_WIDTH + 2.4;
    let mut found: Vec<Transform> = vec![];
    for step in 0..40 {
        // Around the line first, then further and further from it
        let along = (step / 2) as f32 * 6.0 * if step % 2 == 0 { 1.0 } else { -1.0 } + 14.0;
        let t = (along / track.length).rem_euclid(1.0);
        let f = track.frame(t);
        for side in [1.0f32, -1.0] {
            let out = f.left * side;
            let out = Vec3::new(out.x, 0.0, out.z).normalize_or(Vec3::X);
            let front = f.pos + out * reach;
            let clear = [(-0.5, 0.0), (0.0, 0.0), (0.5, 0.0), (-0.5, 1.0), (0.5, 1.0)].iter().all(|(a, b)| {
                let p = front + f.heading * STAND.x * *a + out * STAND.z * *b;
                let (_, d) = track.closest(p.x, p.z);
                let ground = terrain.height(p.x, p.z);
                // On firm ground: never on tall legs, nor in the water
                d > reach - 0.8 && ground < f.pos.y + 1.6 && ground > f.pos.y - 4.0 && ground > WATER_LEVEL + 0.5
            });
            let near = [-0.06f32, 0.0, 0.06].iter().any(|d| track.in_tunnel(t + d) || track.on_bridge(t + d));
            if clear && !near && found.iter().all(|s: &Transform| s.translation.distance(front) > STAND.x + 2.0) {
                found.push(facing(front, -out));
            }
        }
        if found.len() >= 3 {
            break;
        }
    }
    found
}

fn stand() -> (Shape, Shape) {
    let (concrete, steel) = (rgb(0.42, 0.41, 0.39), rgb(0.72, 0.74, 0.77));
    let mut solid = Shape::default();
    let mut metal = Shape::default();
    let half = STAND.x / 2.0;
    for r in 0..ROWS {
        let (y, z) = (0.9 + r as f32 * 0.45, -(r as f32) * 0.95 - 0.6);
        // Each step goes down to the ground, however far it is
        solid.add(&block(Vec3::new(STAND.x, y + 14.0, 0.97), Vec3::new(0.0, (y - 14.0) / 2.0, z), concrete), Transform::IDENTITY);
        let seat = if r % 2 == 0 { rgb(0.55, 0.03, 0.1) } else { rgb(0.75, 0.2, 0.03) };
        solid.add(&block(Vec3::new(STAND.x - 0.6, 0.08, 0.38), Vec3::new(0.0, y + 0.38, z - 0.2), seat), Transform::IDENTITY);
    }
    // The flanks: dark cladding on a steel frame with a stripe of colour that climbs with the steps, instead of bare concrete
    for s in [-1.0f32, 1.0] {
        for r in 0..ROWS {
            let (y, z) = (0.9 + r as f32 * 0.45, -(r as f32) * 0.95 - 0.6);
            let x = s * (half + 0.03);
            solid.add(&block(Vec3::new(0.06, y + 13.1, 0.955), Vec3::new(x, (y - 13.1) / 2.0 - 0.06, z), if r % 2 == 0 { rgb(0.032, 0.036, 0.05) } else { rgb(0.04, 0.045, 0.062) }), Transform::IDENTITY);
            solid.add(&block(Vec3::new(0.08, 0.26, 0.955), Vec3::new(x, y - 0.28, z), rgb(0.72, 0.04, 0.12)), Transform::IDENTITY);
            solid.add(&block(Vec3::new(0.08, 0.07, 0.955), Vec3::new(x, y - 0.5, z), rgb(0.85, 0.84, 0.8)), Transform::IDENTITY);
        }
        // The frame shows on the cladding: posts, rails and braces
        for r in 0..=ROWS {
            let (z, y) = (-(r as f32) * 0.95 - 0.12, 0.45 + (r.min(ROWS - 1)) as f32 * 0.45);
            metal.add(&pole(Vec3::new(s * (half + 0.09), -4.0, z), Vec3::new(s * (half + 0.09), y, z), 0.035, steel), Transform::IDENTITY);
        }
        for k in 0..5 {
            let (z, y) = (-(k as f32) * 0.95 - 0.12, k as f32 * 0.45);
            metal.add(&pole(Vec3::new(s * (half + 0.12), y - 1.7, z), Vec3::new(s * (half + 0.12), y + 0.45, z - 0.95), 0.024, steel), Transform::IDENTITY);
            metal.add(&pole(Vec3::new(s * (half + 0.12), y - 0.5, z), Vec3::new(s * (half + 0.12), y - 0.5, -(ROWS as f32) * 0.95 - 0.12), 0.02, steel), Transform::IDENTITY);
        }
        let back = -(ROWS as f32) * 0.95 - 0.12;
        let top = 0.9 + ROWS as f32 * 0.45;
        metal.add(&pole(Vec3::new(s * half, 1.45, 0.0), Vec3::new(s * half, top + 0.75, back), 0.03, steel), Transform::IDENTITY);
        for r in 0..=ROWS / 2 {
            let f = (r * 2) as f32 / ROWS as f32;
            let foot = Vec3::new(s * half, lerp(0.9, top, f), back * f);
            metal.add(&pole(foot, foot + Vec3::Y * 0.65, 0.022, steel), Transform::IDENTITY);
        }
    }
    // Low wall in front, that carries the advertisements
    solid.add(&block(Vec3::new(STAND.x, 0.93, 0.08), Vec3::new(0.0, 0.55, -0.045), rgb(0.03, 0.03, 0.05)), Transform::IDENTITY);
    let back = -(ROWS as f32) * 0.95 - 0.4;
    metal.add(&pole(Vec3::new(-half, 1.45, 0.0), Vec3::new(half, 1.45, 0.0), 0.03, steel), Transform::IDENTITY);
    for k in 0..=6 {
        let x = lerp(-half, half, k as f32 / 6.0);
        metal.add(&pole(Vec3::new(x, 0.9, 0.0), Vec3::new(x, 1.45, 0.0), 0.025, steel), Transform::IDENTITY);
        metal.add(&pole(Vec3::new(x, 0.0, back), Vec3::new(x, 6.6, back), 0.09, steel), Transform::IDENTITY);
        metal.add(&pole(Vec3::new(x, 6.6, back), Vec3::new(x, 7.2, -0.4), 0.07, steel), Transform::IDENTITY);
        metal.add(&pole(Vec3::new(x, 5.0, back), Vec3::new(x, 6.85, back + 2.6), 0.045, steel), Transform::IDENTITY);
    }
    // Roof: a light sheet on its beams
    let roof = Shape::rounded_box(Vec3::new(STAND.x + 0.8, 0.09, -back + 0.6), 0.03).tinted(rgb(0.82, 0.83, 0.86));
    solid.add(&roof, Transform::from_xyz(0.0, 7.0, back / 2.0 - 0.1).with_rotation(Quat::from_rotation_x(-(0.6f32 / -back).atan())));
    solid.add(&block(Vec3::new(STAND.x + 0.8, 0.5, 0.08), Vec3::new(0.0, 7.2, 0.12), rgb(0.8, 0.03, 0.12)), Transform::IDENTITY);
    (solid, metal)
}

fn person(rng: &mut Rng, cheering: bool) -> Shape {
    // Mostly quiet clothes, and here and there the bright colours of a supporter
    let shirts = [0xb63a42u32, 0xc99a6b, 0x4a6b94, 0xe4e0d8, 0x5d7f63, 0xd9b54c, 0x5f4a72, 0x2b333c, 0xc4683c, 0x4d8790, 0x8b8f93, 0xece7dc, 0x36425a, 0x7a5a48, 0xa9b8c4, 0x1f2226];
    let hex = |c: u32| Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8).to_linear().to_vec4();
    let shade = rng.range(0.7, 1.12);
    let shirt = (hex(shirts[rng.below(shirts.len())]).truncate() * shade).extend(1.0);
    let trousers = hex([0x23304au32, 0x2b2b2e, 0x5a4a3a, 0x6f7276, 0x39455c][rng.below(5)]);
    let skin = hex([0xf1c9a5u32, 0xe0ac7e, 0xb97a4f, 0x8a5533, 0x5a3823][rng.below(5)]);
    let hair = hex([0x1b1411u32, 0x3a2618, 0x6d4a2a, 0xb58a4a, 0x8d8d8d, 0xc8102e][rng.below(6)]);
    let mut p = Shape::lathe_y(&[(0.0, 0.15), (0.12, 0.2), (0.42, 0.19), (0.56, 0.13), (0.6, 0.05)], 8).smooth(1.2).tinted(shirt);
    p.add(&Shape::sphere(0.115, 8).tinted(skin), Transform::from_xyz(0.0, 0.73, 0.0));
    p.add(&Shape::sphere(0.122, 8).tinted(hair), Transform::from_xyz(0.0, 0.76, -0.025));
    // A cap in the colours of the race for some
    if rng.chance(0.28) {
        let cap = hex([0xd3303du32, 0xf08a24, 0xf2efe8, 0x23262c][rng.below(4)]);
        p.add(&Shape::lathe_y(&[(0.0, 0.128), (0.05, 0.12), (0.1, 0.07), (0.115, 0.0)], 10).smooth(1.2).tinted(cap), Transform::from_xyz(0.0, 0.775, -0.012));
        p.add(&Shape::rounded_box(Vec3::new(0.15, 0.014, 0.1), 0.006).tinted(cap), Transform::from_xyz(0.0, 0.785, 0.14));
    }
    for s in [-1.0f32, 1.0] {
        let shoulder = Vec3::new(0.18 * s, 0.5, 0.0);
        let hand = if cheering { Vec3::new((0.25 + rng.f() * 0.15) * s, 0.95 + rng.f() * 0.12, 0.12) } else { Vec3::new(0.2 * s, 0.18, 0.2) };
        p.add(&Shape::tube(&[shoulder, shoulder.lerp(hand, 0.5) + Vec3::X * 0.05 * s, hand], |f| 0.05 - f * 0.012, 5).tinted(if cheering { skin } else { shirt }), Transform::IDENTITY);
    }
    // Knees: they are seated or stand on the step
    for s in [-1.0f32, 1.0] {
        let leg = [Vec3::new(0.09 * s, 0.03, 0.0), Vec3::new(0.11 * s, 0.05, 0.36), Vec3::new(0.11 * s, -0.36, 0.4)];
        p.add(&Shape::tube(&leg, |f| 0.082 - f * 0.024, 6).tinted(trousers), Transform::IDENTITY);
    }
    p
}

/// The gantry over the start line; +Z looks at the drivers on the grid
fn gantry(half: f32) -> (Shape, Shape) {
    let (mut solid, mut metal) = (Shape::default(), Shape::default());
    let steel = rgb(0.75, 0.77, 0.8);
    for s in [-1.0f32, 1.0] {
        for (dx, dz) in [(-0.22, -0.22), (0.22, -0.22), (0.22, 0.22), (-0.22, 0.22)] {
            metal.add(&pole(Vec3::new(half * s + dx, -7.0, dz), Vec3::new(half * s + dx, 7.6, dz), 0.045, steel), Transform::IDENTITY);
        }
        for k in 0..13 {
            let y = k as f32 * 0.6;
            let turn = if k % 2 == 0 { 1.0 } else { -1.0 };
            for z in [-0.22, 0.22] {
                metal.add(&pole(Vec3::new(half * s - 0.22 * turn, y, z), Vec3::new(half * s + 0.22 * turn, y + 0.6, z), 0.022, steel), Transform::IDENTITY);
            }
            for x in [-0.22, 0.22] {
                metal.add(&pole(Vec3::new(half * s + x, y, -0.22 * turn), Vec3::new(half * s + x, y + 0.6, 0.22 * turn), 0.022, steel), Transform::IDENTITY);
            }
        }
        solid.add(&block(Vec3::new(0.9, 14.0, 0.9), Vec3::new(half * s, -6.85, 0.0), rgb(0.4, 0.39, 0.37)), Transform::IDENTITY);
    }
    // The board, framed by a chequered band above and below
    solid.add(&block(Vec3::new(half * 2.0 + 1.4, 1.9, 0.62), Vec3::new(0.0, 6.55, 0.0), rgb(0.02, 0.012, 0.045)), Transform::IDENTITY);
    let cells = ((half * 2.0 + 1.4) / 0.3) as usize;
    for i in 0..cells {
        for j in 0..2 {
            let white = (i + j) % 2 == 0;
            let x = (i as f32 + 0.5 - cells as f32 / 2.0) * 0.3;
            for y in [7.36, 5.44] {
                for z in [0.315, -0.315] {
                    let c = if white { rgb(0.85, 0.85, 0.85) } else { rgb(0.015, 0.015, 0.018) };
                    solid.add(&Shape::rounded_box(Vec3::new(0.3, 0.15, 0.02), 0.001).tinted(c), Transform::from_xyz(x, y + j as f32 * 0.15, z));
                }
            }
        }
    }
    // Hood of the lights
    solid.add(&block(Vec3::new(3.7, 0.72, 0.3), Vec3::new(0.0, 4.95, 0.0), rgb(0.02, 0.02, 0.024)), Transform::IDENTITY);
    (solid, metal)
}

fn chevrons() -> Shape {
    let mut s = block(Vec3::new(1.7, 0.75, 0.05), Vec3::Y * 1.05, rgb(0.82, 0.82, 0.82));
    for k in 0..3 {
        for (y, turn) in [(0.17, -0.75f32), (-0.17, 0.75)] {
            s.add(&Shape::rounded_box(Vec3::new(0.52, 0.2, 0.03), 0.004).tinted(rgb(0.75, 0.02, 0.03)), Transform::from_xyz(-0.5 + k as f32 * 0.5, 1.05 + y, 0.02).with_rotation(Quat::from_rotation_z(turn)));
        }
    }
    for x in [-0.6, 0.6] {
        s.add(&pole(Vec3::new(x, -1.5, -0.05), Vec3::new(x, 1.4, -0.05), 0.035, rgb(0.5, 0.5, 0.52)), Transform::IDENTITY);
    }
    s
}

fn balloon(seed: u32) -> Shape {
    let mut rng = Rng::new(seed);
    let palettes = [[0xe63946u32, 0xf1faee], [0xff8c42, 0xffd23f], [0x3d5a98, 0xf4f4f4], [0x6a2c91, 0xff5d8f], [0x2a9d8f, 0xe9c46a]];
    let pick = palettes[rng.below(palettes.len())];
    let hex = |c: u32| Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8).to_linear().to_vec4();
    let profile: Vec<(f32, f32)> = (0..=22)
        .map(|k| {
            let f = k as f32 / 22.0;
            // Narrow mouth, wide shoulders
            let a = f * PI;
            (3.5 + f * 17.0, (a.sin().powf(0.72) * 8.2 * lerp(0.72, 1.06, f)).max(if f < 0.5 { 1.5 } else { 0.0 }))
        })
        .collect();
    let mut s = Shape::lathe_y(&profile, 48).smooth(1.0);
    for v in &mut s.vertices {
        let gore = ((v.pos.z.atan2(v.pos.x) / TAU + 0.5) * 12.0) as usize;
        v.color = hex(pick[gore % 2]);
        // Each panel bulges between two ropes
        let bulge = ((v.pos.z.atan2(v.pos.x) / TAU + 0.5) * 12.0 * PI).sin().abs();
        let r = Vec2::new(v.pos.x, v.pos.z) * (0.97 + 0.035 * bulge);
        v.pos = Vec3::new(r.x, v.pos.y, r.y);
    }
    s.add(&block(Vec3::new(1.5, 1.1, 1.5), Vec3::Y * 0.1, rgb(0.24, 0.13, 0.05)), Transform::IDENTITY);
    for (x, z) in [(-0.7, -0.7), (0.7, -0.7), (0.7, 0.7), (-0.7, 0.7)] {
        s.add(&pole(Vec3::new(x, 0.6, z), Vec3::new(x * 1.6, 3.6, z * 1.6), 0.03, rgb(0.1, 0.1, 0.1)), Transform::IDENTITY);
    }
    s
}

pub fn spawn(commands: &mut Commands, race: &Race, finishes: &Finishes, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let mut rng = Rng::phase(track.spec.look(), "life");
    let matt = finishes.0[&Finish::Matt].clone();
    let metal = finishes.0[&Finish::Metal].clone();
    let half = track.width() / 2.0;

    // Stands
    let (solid, frame) = stand();
    let (solid, frame) = (meshes.add(solid.mesh()), meshes.add(frame.mesh()));
    let cloth = materials.add(StandardMaterial { perceptual_roughness: 0.8, double_sided: true, cull_mode: None, ..default() });
    let flag = meshes.add(flag_shape(0.0).mesh());
    let mut masts = Shape::default();
    for at in stands(race) {
        commands.spawn((Level, at, Mesh3d(solid.clone()), MeshMaterial3d(matt.clone())));
        commands.spawn((Level, at, Mesh3d(frame.clone()), MeshMaterial3d(metal.clone())));
        for group in 0..4 {
            let mut people = Shape::default();
            for r in 0..ROWS {
                for s in 0..36 {
                    if s % 4 != (group + r) % 4 || !rng.chance(0.82) {
                        continue;
                    }
                    let cheering = rng.chance(0.35);
                    let up = if cheering { 0.62 } else { 0.42 };
                    let seat = Vec3::new((s as f32 - 17.5) * 0.64 + rng.centered() * 0.14, 0.9 + r as f32 * 0.45 + up, -(r as f32) * 0.95 - 0.72);
                    people.add(&person(&mut rng, cheering), Transform::from_translation(seat).with_rotation(Quat::from_rotation_y(rng.centered() * 0.9)).with_scale(Vec3::splat(rng.range(0.92, 1.08))));
                }
            }
            commands.spawn((Level, Crowd { home: at.translation, phase: group as f32 * 1.7 }, at, Mesh3d(meshes.add(people.mesh())), MeshMaterial3d(matt.clone())));
        }
        for k in 0..4 {
            let foot = at.transform_point(Vec3::new((k as f32 - 1.5) * 7.6, 6.6, -6.1));
            masts.add(&pole(foot, foot + Vec3::Y * 4.2, 0.045, rgb(0.8, 0.8, 0.82)), Transform::IDENTITY);
            let tint = [rgb(0.85, 0.05, 0.14), rgb(0.95, 0.42, 0.05), rgb(0.95, 0.72, 0.1), rgb(0.2, 0.35, 0.85)][k];
            let colored = materials.add(StandardMaterial { base_color: Color::linear_rgb(tint.x, tint.y, tint.z), ..materials.get(&cloth).cloned().unwrap_or_default() });
            commands.spawn((Level, Flag, Transform::from_translation(foot + Vec3::Y * 3.4).with_rotation(Quat::from_rotation_y(-0.7)), Mesh3d(flag.clone()), MeshMaterial3d(colored)));
        }
    }

    if !track.arena {
        // Gantry, far enough after the line to be read from the grid
        let f = track.frame(GANTRY / track.length);
        let at = facing(f.pos, -f.heading);
        let (solid, frame) = gantry(half + SHOULDER_WIDTH + 0.9);
        commands.spawn((Level, at, Mesh3d(meshes.add(solid.mesh())), MeshMaterial3d(matt.clone())));
        commands.spawn((Level, at, Mesh3d(meshes.add(frame.mesh())), MeshMaterial3d(metal.clone())));
        let lens = meshes.add(Shape::sphere(0.24, 20).mesh());
        for k in 0..5 {
            let material = materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.03, 0.03), perceptual_roughness: 0.2, emissive_exposure_weight: 1.0, opaque_render_method: OpaqueRendererMethod::Forward, ..default() });
            let place = at * Transform::from_xyz((k as f32 - 2.0) * 0.68, 4.95, 0.12).with_scale(Vec3::new(1.0, 1.0, 0.5));
            commands.spawn((Level, StartLamp(k), place, Mesh3d(lens.clone()), MeshMaterial3d(material)));
        }

        // Boards on the outside of the sharp bends
        let mut boards = Shape::default();
        let board = chevrons();
        let steps = (track.length / 5.0) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let (a, b) = (track.frame(t), track.frame(t + 6.0 / track.length));
            // Positive when the road turns left
            let bend = a.heading.cross(b.heading).y;
            if bend.abs() < 0.16 || track.in_tunnel(t) || track.on_bridge(t) {
                continue;
            }
            let out = a.left * -bend.signum();
            let out = Vec3::new(out.x, 0.0, out.z).normalize_or(Vec3::X);
            let p = a.pos + out * (half + SHOULDER_WIDTH + 2.6);
            let ground = terrain.ground(track, p.x, p.z);
            if track.closest(p.x, p.z).1 < half + SHOULDER_WIDTH + 1.5 || (ground - a.pos.y).abs() > 2.5 {
                continue;
            }
            // The arrows point to where the road goes
            let mut at = facing(Vec3::new(p.x, ground, p.z), (-out * 0.55 - a.heading).normalize());
            if at.rotation.mul_vec3(Vec3::X).dot(-out) < 0.0 {
                at.scale.x = -1.0;
            }
            boards.add(&board, at);
        }
        if !boards.is_empty() {
            commands.spawn((Level, Mesh3d(meshes.add(boards.mesh())), MeshMaterial3d(matt.clone())));
        }
    }
    if !masts.is_empty() {
        commands.spawn((Level, Mesh3d(meshes.add(masts.mesh())), MeshMaterial3d(metal.clone())));
    }

    // Wind turbines, on the highest ground away from the road
    let white = rgb(0.8, 0.82, 0.84);
    let tower = Shape::lathe_y(&[(-3.0, 1.15), (0.0, 1.1), (42.0, 0.62)], 20).tinted(white);
    let mut top = tower;
    top.add(&Shape::rounded_box(Vec3::new(1.9, 1.9, 4.6), 0.5).tinted(white), Transform::from_xyz(0.0, 42.6, -0.4));
    let mut blades = Shape::sphere(0.95, 16).tinted(white);
    for k in 0..3 {
        let rows: Vec<Vec<Vec3>> = (0..=10)
            .map(|j| {
                let f = j as f32 / 10.0;
                let chord = lerp(1.7, 0.32, f) * smoothstep(-0.12, 0.16, f);
                let twist = lerp(0.55, 0.04, f);
                (0..10)
                    .map(|i| {
                        let a = i as f32 / 10.0 * TAU;
                        let p = Vec2::from_angle(twist).rotate(Vec2::new(a.cos() * chord * 0.5, a.sin() * chord * 0.09));
                        Vec3::new(p.x, 0.5 + f * 19.0, p.y)
                    })
                    .collect()
            })
            .collect();
        blades.add(&Shape::grid(&rows, true).smooth(1.0).tinted(white), Transform::from_rotation(Quat::from_rotation_z(k as f32 * TAU / 3.0)));
    }
    let (top, blades) = (meshes.add(top.mesh()), meshes.add(blades.mesh()));
    let mut spots: Vec<(f32, Vec3)> = (0..500)
        .filter_map(|_| {
            let (x, z) = (rng.centered() * terrain.size * 0.88, rng.centered() * terrain.size * 0.88);
            let h = terrain.height(x, z);
            (h > 6.0 && terrain.normal(x, z).y > 0.8 && track.closest(x, z).1 > 85.0).then_some((h, Vec3::new(x, h, z)))
        })
        .collect();
    spots.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut chosen: Vec<Vec3> = vec![];
    // None around the old villages
    let wanted = if track.streets.is_empty() { 4 } else { 0 };
    for (_, p) in spots {
        if chosen.len() < wanted && chosen.iter().all(|c| c.distance(p) > 70.0) {
            chosen.push(p);
        }
    }
    for p in chosen {
        let at = Transform::from_translation(p).with_rotation(Quat::from_rotation_y(0.9));
        commands.spawn((Level, at, Mesh3d(top.clone()), MeshMaterial3d(matt.clone())));
        commands.spawn((Level, Rotor(rng.f() * TAU), at * Transform::from_xyz(0.0, 42.6, 2.4), Mesh3d(blades.clone()), MeshMaterial3d(matt.clone())));
    }

    // Balloons
    for k in 0..5 {
        let a = (k as f32 + rng.f() * 0.7) / 5.0 * TAU;
        let far = rng.range(230.0, 620.0);
        let home = Vec3::new(a.cos() * far, rng.range(75.0, 170.0), a.sin() * far);
        commands.spawn((Level, Balloon { home, phase: rng.f() * TAU }, Transform::from_translation(home), Mesh3d(meshes.add(balloon(k + track.spec.look()).mesh())), MeshMaterial3d(cloth.clone()), NotShadowCaster));
    }
}

/// A cloth that waves, held at x = 0
fn flag_shape(time: f32) -> Shape {
    let at = |i: usize, j: usize| {
        let (f, g) = (i as f32 / 14.0, j as f32 / 4.0);
        let wave = (f * 7.5 - time * 7.0 + g * 0.7).sin() * 0.16 * f + (f * 3.0 - time * 4.1).sin() * 0.1 * f;
        Vec3::new(f * 1.55, g * 0.8 - f * f * 0.12, wave)
    };
    let mut s = Shape::default();
    for i in 0..=14 {
        for j in 0..=4 {
            let (a, b) = (at((i + 1).min(14), j) - at(i.saturating_sub(1), j), at(i, (j + 1).min(4)) - at(i, j.saturating_sub(1)));
            s.vertex(at(i, j), a.cross(b).normalize_or(Vec3::Z), Vec2::ZERO, Vec4::ONE);
        }
    }
    for i in 0..14u32 {
        for j in 0..4u32 {
            let k = i * 5 + j;
            s.quad(k, k + 5, k + 6, k + 1);
        }
    }
    s
}

#[allow(clippy::type_complexity)]
pub fn animate(
    race: Option<Res<Race>>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut crowd: Query<(&Crowd, &mut Transform), (Without<Rotor>, Without<Balloon>)>,
    mut rotors: Query<(&Rotor, &mut Transform), Without<Balloon>>,
    mut balloons: Query<(&Balloon, &mut Transform, &mut Visibility)>,
    lamps: Query<(&StartLamp, &MeshMaterial3d<StandardMaterial>)>,
    flags: Query<&Mesh3d, With<Flag>>,
) {
    let Some(race) = race else { return };
    let w = &race.world;
    let sky = &w.weather.sky;
    let now = time.elapsed_secs();
    let wind = 1.0 + sky.storm * 2.0 + sky.rain * 0.6;
    for (c, mut at) in &mut crowd {
        let near = w.karts.iter().map(|k| k.body.pos.distance(c.home)).fold(f32::MAX, f32::min);
        let mut joy = smoothstep(45.0, 14.0, near);
        if !matches!(w.phase, Phase::Racing) {
            joy = if w.phase == Phase::Finished { 1.0 } else { 0.25 };
        }
        at.translation = c.home + Vec3::Y * ((now * 6.2 + c.phase).sin().abs() * 0.17 * joy);
    }
    for (r, mut at) in &mut rotors {
        let turn = now * 0.9 * wind + r.0;
        at.rotation = Quat::from_rotation_y(0.9) * Quat::from_rotation_z(turn);
    }
    let calm = sky.rain < 0.1 && sky.snow < 0.1 && sky.storm < 0.1 && sky.fog < 0.4;
    for (b, mut at, mut visible) in &mut balloons {
        visible.set_if_neq(if calm { Visibility::Inherited } else { Visibility::Hidden });
        let t = now * 0.02 + b.phase;
        at.translation = b.home + Vec3::new(t.sin() * 60.0, (now * 0.11 + b.phase).sin() * 6.0, (t * 0.8).cos() * 60.0);
        at.rotation = Quat::from_rotation_y(now * 0.03 + b.phase);
    }
    // Five red lights one after the other, then green
    let (red, green) = match w.phase {
        Phase::Countdown(left) => (((3.0 - left) / 3.0 * 5.0 + 1.0) as usize, false),
        Phase::Racing if w.time < 3.0 => (5, true),
        _ => (0, false),
    };
    let power = 26_000.0 * (1.0 - race.daylight.night * 0.997);
    for (lamp, material) in &lamps {
        let wanted = if lamp.0 >= red { LinearRgba::BLACK } else if green { LinearRgba::rgb(power * 0.03, power, power * 0.18) } else { LinearRgba::rgb(power, power * 0.02, power * 0.01) };
        if materials.get(&material.0).is_some_and(|m| m.emissive != wanted) {
            if let Some(m) = materials.get_mut(&material.0) {
                m.into_inner().emissive = wanted;
            }
        }
    }
    if let Some(mesh) = flags.iter().next() {
        if let Some(m) = meshes.get_mut(&mesh.0) {
            *m.into_inner() = flag_shape(now * wind.sqrt()).mesh();
        }
    }
}
